import { vi } from 'vitest'

/**
 * Stand-ins for the renderer's terminal tests: xterm, the layout jsdom does
 * not do, and `ResizeObserver`. The preload's bridge is `bridge.testkit.ts`.
 *
 * xterm needs a canvas and a layout engine, and jsdom has neither, so the
 * terminal tests assert the logic the desktop wraps around it - which preferences a
 * terminal is built with, when a pane is fitted, which change tells a pty its
 * grid - against a fake that does only what that logic touches. What xterm
 * then paints is the diagnostic drivers' to look at (docs/TESTING.md).
 *
 * The xterm part is shaped as a module so one file can stand in for all of
 * them:
 *
 *   vi.mock('@xterm/xterm', () => import('./terminal.testkit'))
 *   vi.mock('@xterm/addon-fit', () => import('./terminal.testkit'))
 */

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

export interface Box {
  left?: number
  top?: number
  width: number
  height: number
}

const boxes = new WeakMap<Element, Box>()
let textMetrics: ((element: HTMLElement) => Box | null) | null = null

/** The box `element` lays out at: its own, or the nearest ancestor's. */
function declaredBox(element: Element): Box | null {
  for (let at: Element | null = element; at !== null; at = at.parentElement) {
    const box = boxes.get(at)
    if (box !== undefined) return box
  }
  return null
}

function rect({ left = 0, top = 0, width, height }: Box): DOMRect {
  return {
    x: left,
    y: top,
    left,
    top,
    width,
    height,
    right: left + width,
    bottom: top + height,
    toJSON: () => ({})
  }
}

/**
 * The boxes elements are drawn at, as a test declares them.
 *
 * An element without a box of its own fills its nearest ancestor that has one,
 * which is what the terminal containers do (`width: 100%; height: 100%`), and
 * an element outside the document measures 0x0, as it does in a browser.
 * `text` sizes a text probe instead - the span `estimateGrid` measures a font
 * with - so a test can say what a font measures at a given size.
 */
export const layout = {
  set(element: Element, box: Box): void {
    boxes.set(element, box)
  },
  text(metrics: ((element: HTMLElement) => Box | null) | null): void {
    textMetrics = metrics
  },
  install(): void {
    vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      if (!this.isConnected) return rect({ width: 0, height: 0 })
      if (textMetrics !== null && this instanceof HTMLElement) {
        const measured = textMetrics(this)
        if (measured !== null) return rect(measured)
      }
      return rect(declaredBox(this) ?? { width: 0, height: 0 })
    })
  }
}

// ---------------------------------------------------------------------------
// ResizeObserver
// ---------------------------------------------------------------------------

/** jsdom has none. `notifyAll` is the browser noticing every observed box. */
export class FakeResizeObserver {
  static live = new Set<FakeResizeObserver>()

  readonly targets = new Set<Element>()

  constructor(private readonly callback: ResizeObserverCallback) {
    FakeResizeObserver.live.add(this)
  }

  observe(target: Element): void {
    this.targets.add(target)
  }

  unobserve(target: Element): void {
    this.targets.delete(target)
  }

  disconnect(): void {
    this.targets.clear()
    FakeResizeObserver.live.delete(this)
  }

  static notifyAll(): void {
    for (const observer of FakeResizeObserver.live) {
      if (observer.targets.size > 0) observer.callback([], observer as unknown as ResizeObserver)
    }
  }
}

// ---------------------------------------------------------------------------
// xterm
// ---------------------------------------------------------------------------

/**
 * How big a cell is at a given font size, for the fake fit. Round numbers so a
 * test can work out the grid it expects by hand: half the point size across,
 * one and a quarter down - 7x17.5 at 14px, 10x25 at 20px.
 */
export function fakeCell(fontSize: number): { width: number; height: number } {
  return { width: fontSize * 0.5, height: fontSize * 1.25 }
}

interface Addon {
  activate: (terminal: Terminal) => void
  dispose: () => void
}

type Listener<T> = (value: T) => void

/** The surface of xterm's `Terminal` the desktop's code reaches for, and no more. */
export class Terminal {
  static instances: Terminal[] = []

  options: Record<string, unknown>
  cols: number
  rows: number
  /** The container `open` was given. */
  parent: HTMLElement | null = null
  /** xterm's own root, which holds the screen; here the container itself. */
  element: HTMLElement | undefined
  /** xterm's helper textarea, where it takes keys: the document's active element while it has the keyboard. */
  textarea: HTMLTextAreaElement | undefined
  disposed = false
  readonly written: string[] = []
  readonly unicode = { activeVersion: '6' }
  private readonly bufferListeners = new Set<Listener<{ type: string }>>()
  readonly buffer = {
    active: { type: 'normal', viewportY: 0, baseY: 0, cursorX: 0, cursorY: 0, getLine: (): undefined => undefined },
    onBufferChange: (listener: Listener<{ type: string }>): { dispose: () => void } => {
      this.bufferListeners.add(listener)
      return { dispose: () => this.bufferListeners.delete(listener) }
    }
  }

  /** The program going to the alternate screen, or back to the main one. */
  screen(type: 'normal' | 'alternate'): void {
    this.buffer.active.type = type
    for (const listener of this.bufferListeners) listener(this.buffer.active)
  }

  scrollToLine(line: number): void {
    this.buffer.active.viewportY = line
  }

  /** How often it was emptied. */
  resets = 0
  reset(): void {
    this.resets++
  }
  private readonly dataListeners = new Set<Listener<string>>()

  constructor(options: Record<string, unknown>) {
    this.options = { ...options }
    this.cols = Number(options['cols'])
    this.rows = Number(options['rows'])
    Terminal.instances.push(this)
  }

  loadAddon(addon: Addon): void {
    addon.activate(this)
  }

  open(container: HTMLElement): void {
    this.parent = container
    this.element = container
    const screen = document.createElement('div')
    screen.className = 'xterm-screen'
    container.appendChild(screen)
    this.textarea = document.createElement('textarea')
    this.textarea.className = 'xterm-helper-textarea'
    container.appendChild(this.textarea)
  }

  resize(cols: number, rows: number): void {
    this.cols = cols
    this.rows = rows
  }

  onData(listener: Listener<string>): { dispose: () => void } {
    this.dataListeners.add(listener)
    return { dispose: () => this.dataListeners.delete(listener) }
  }

  onBinary(_listener: Listener<string>): { dispose: () => void } {
    return { dispose: () => undefined }
  }

  /** Types as if the user had: what `onData` would hand the desktop. */
  type(data: string): void {
    for (const listener of this.dataListeners) listener(data)
  }

  /** The key handler the desktop attached, which `press` runs as xterm would. */
  keyHandler: ((event: KeyboardEvent) => boolean) | null = null
  /** What is selected, as a test sets it. */
  selection = ''
  readonly pasted: string[] = []

  attachCustomKeyEventHandler(handler: (event: KeyboardEvent) => boolean): void {
    this.keyHandler = handler
  }

  /**
   * A keydown, through the desktop's handler. True when it would go on to xterm, and
   * so to the program; false when the desktop answered it.
   */
  press(init: KeyboardEventInit): boolean {
    if (this.keyHandler === null) throw new Error('no key handler attached')
    return this.keyHandler(new KeyboardEvent('keydown', { cancelable: true, ...init }))
  }

  /** Read at once, where xterm reads what it is given a moment later. */
  write(data: string, read?: () => void): void {
    if (data !== '') this.written.push(data)
    read?.()
  }

  private readonly oscHandlers = new Map<number, Set<(body: string) => boolean | Promise<boolean>>>()

  /** xterm's parser, as far as an OSC handler goes. */
  readonly parser = {
    registerCsiHandler: () => ({ dispose: () => undefined }),
    registerDcsHandler: () => ({ dispose: () => undefined }),
    registerOscHandler: (
      ident: number,
      handler: (body: string) => boolean | Promise<boolean>
    ): { dispose: () => void } => {
      const set = this.oscHandlers.get(ident) ?? new Set()
      set.add(handler)
      this.oscHandlers.set(ident, set)
      return { dispose: () => set.delete(handler) }
    }
  }

  /**
   * The program writing `ESC ] <ident> ; <body> BEL`, as xterm's parser hands
   * it on: to the handlers registered for `ident`, newest first, until one
   * says it handled it. False when none did, and xterm would ignore it.
   */
  osc(ident: number, body: string): boolean {
    const handlers = [...(this.oscHandlers.get(ident) ?? [])].reverse()
    return handlers.some((handler) => handler(body) === true)
  }

  /** The one terminal holding the keyboard, as a page has one focused element. */
  static focused: Terminal | null = null

  /** Whether this terminal holds the keyboard, which is when its cursor is solid and any other's is hollow. */
  get hasFocus(): boolean {
    return Terminal.focused === this
  }

  /**
   * Where xterm keeps whether the cursor is drawn at all: not until the
   * terminal has had the keyboard once, outline included.
   */
  readonly _core = {
    coreService: { isCursorInitialized: false },
    /** The renderer's measure of the screen, which the scrollbar is sized against. */
    _renderService: { dimensions: { css: { canvas: { height: 0 } } } },
    /**
     * xterm's viewport: the screen height its scrollbar was last sized for, and
     * how often it was asked to read again. The real one reads at its next
     * frame; this one reads at once.
     */
    _viewport: {
      scrollbarHeight: 0,
      syncs: 0,
      queueSync: (): void => {
        this._core._viewport.syncs++
        this._core._viewport.scrollbarHeight = this._core._renderService.dimensions.css.canvas.height
      }
    }
  }
  private readonly renderListeners = new Set<Listener<{ start: number; end: number }>>()

  onRender(listener: Listener<{ start: number; end: number }>): { dispose: () => void } {
    this.renderListeners.add(listener)
    return { dispose: () => this.renderListeners.delete(listener) }
  }

  /**
   * xterm drawing the screen at `height`, as it does when a terminal it held
   * off screen comes on: the renderer takes the size it was held at and draws,
   * and nothing tells the viewport.
   */
  draw(height: number): void {
    this._core._renderService.dimensions.css.canvas.height = height
    for (const listener of this.renderListeners) listener({ start: 0, end: this.rows - 1 })
  }

  /** The row ranges the screen was asked to draw again. */
  readonly refreshed: [number, number][] = []

  refresh(start: number, end: number): void {
    this.refreshed.push([start, end])
  }

  focus(): void {
    Terminal.focused = this
    this._core.coreService.isCursorInitialized = true
    this.textarea?.focus()
  }

  blur(): void {
    if (Terminal.focused === this) Terminal.focused = null
    this.textarea?.blur()
  }
  hasSelection(): boolean {
    return this.selection !== ''
  }
  getSelection(): string {
    return this.selection
  }
  clearSelection(): void {
    this.selection = ''
  }
  paste(text: string): void {
    this.pasted.push(text)
  }

  dispose(): void {
    this.disposed = true
    this.blur()
  }
}

/**
 * FitAddon, fitting to the box the container measures and the fake cell size.
 *
 * Like the real one, it fits a 0x0 container to the smallest grid it allows -
 * which is the resize a hidden pane must never send - rather than declining.
 */
export class FitAddon implements Addon {
  static instances: FitAddon[] = []

  fits = 0
  private terminal: Terminal | null = null

  constructor() {
    FitAddon.instances.push(this)
  }

  activate(terminal: Terminal): void {
    this.terminal = terminal
  }

  proposeDimensions(): { cols: number; rows: number } | undefined {
    const terminal = this.terminal
    if (terminal === null || terminal.parent === null) return undefined
    const box = terminal.parent.getBoundingClientRect()
    const cell = fakeCell(Number(terminal.options['fontSize']))
    return { cols: Math.max(2, Math.floor(box.width / cell.width)), rows: Math.max(1, Math.floor(box.height / cell.height)) }
  }

  fit(): void {
    const size = this.proposeDimensions()
    if (size === undefined) return
    this.fits++
    this.terminal?.resize(size.cols, size.rows)
  }

  dispose(): void {}
}

export class Unicode11Addon implements Addon {
  activate(): void {}
  dispose(): void {}
}

export class SerializeAddon implements Addon {
  activate(): void {}
  dispose(): void {}
}

type LinkCallback = (event: MouseEvent, text: string) => void

/**
 * The web links addon, keeping what it was handed. A test plays xterm with it:
 * `options.hover` and `options.leave` are what xterm calls as the pointer
 * crosses a web address on screen, and `handler` is xterm following one.
 */
export class WebLinksAddon implements Addon {
  static instances: WebLinksAddon[] = []

  disposed = false

  constructor(
    readonly handler: LinkCallback | undefined,
    readonly options: { hover?: LinkCallback; leave?: LinkCallback } = {}
  ) {
    WebLinksAddon.instances.push(this)
  }

  activate(): void {}
  dispose(): void {
    this.disposed = true
  }
}

/**
 * jsdom has no WebGL, so the real addon would throw on load; this one loads,
 * counts the times its glyph atlas was cleared, and loses its GL context when
 * a test says so.
 */
export class WebglAddon implements Addon {
  static instances: WebglAddon[] = []
  /** Whether every terminal in the page draws its text in gray. */
  static grayscaleText = false
  /** How many of the next loads fail, as the real addon's does where no WebGL2 context can be made. */
  static failingLoads = 0

  disposed = false
  atlasClears = 0
  private readonly lossListeners = new Set<() => void>()

  constructor() {
    WebglAddon.instances.push(this)
  }

  activate(): void {
    if (WebglAddon.failingLoads > 0) {
      WebglAddon.failingLoads--
      throw new Error('WebGL2 is not supported')
    }
  }
  dispose(): void {
    this.disposed = true
  }
  onContextLoss(listener: () => void): { dispose: () => void } {
    this.lossListeners.add(listener)
    return { dispose: () => this.lossListeners.delete(listener) }
  }
  clearTextureAtlas(): void {
    this.atlasClears++
  }

  /** The GL context lost for good, as xterm reports it once it has stopped waiting for it back. */
  loseContext(): void {
    for (const listener of [...this.lossListeners]) listener()
  }
}
