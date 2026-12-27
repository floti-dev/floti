import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { Terminal } from '@xterm/xterm'
import { screenText } from './terminal'
import { answerNothingWhile } from './terminalAnswers'
import { createTerminalFind } from './terminalFind'

/**
 * The real xterm, opened in jsdom, for the parts of it the desktop reaches that have
 * no public handle. `keepScrollbarInStep` in `terminal.ts` sizes the scrollbar
 * through xterm's own viewport and renderer, and leaves a terminal alone when
 * they are not where it looks. An xterm that moved them would bring the dead
 * scrollbar back with nothing failing, so this is what fails instead.
 *
 * And the parts whose meaning only the real buffer shows: which rows xterm
 * wrapped, which the terminal inspector (`screenText`) undoes.
 */

const opened: Terminal[] = []

afterEach(() => {
  for (const term of opened.splice(0)) term.dispose()
  document.body.replaceChildren()
  vi.unstubAllGlobals()
})

describe('the xterm Floti builds on', () => {
  it('keeps its viewport and its renderer’s screen size where the scrollbar is kept in step through them', () => {
    // jsdom has no media queries; xterm asks one for the pixel ratio.
    vi.stubGlobal('matchMedia', (query: string) => ({
      matches: false,
      media: query,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined
    }))
    const term = new Terminal({ cols: 80, rows: 24 })
    opened.push(term)
    const box = document.createElement('div')
    document.body.appendChild(box)
    term.open(box)

    const core = (term as unknown as {
      _core?: {
        _viewport?: { queueSync?: unknown }
        _renderService?: { dimensions?: { css?: { canvas?: { height?: unknown } } } }
      }
    })._core
    expect(typeof core?._viewport?.queueSync).toBe('function')
    expect(typeof core?._renderService?.dimensions?.css?.canvas?.height).toBe('number')
    expect(typeof term.onRender).toBe('function')
  })

  it('reads a line wider than the terminal back whole, with the lines around it kept apart', async () => {
    const term = new Terminal({ cols: 10, rows: 5 })
    opened.push(term)
    // Ten columns: its first row ends on the space after "ab".
    const long = 'cwd=C:\\ab long\\path'
    await new Promise<void>((resolve) => term.write(`before\r\n${long}\r\nafter`, resolve))

    expect(screenText(term)).toBe(`before\n${long}\nafter\n`)
  })
})

describe('what a program asks of its terminal', () => {
  // DA1, DA2, status, cursor, modes, a setting, colours.
  const QUESTIONS = ['\x1b[c', '\x1b[>c', '\x1b[5n', '\x1b[6n', '\x1b[?6n', '\x1b[4$p', '\x1b[?25$p', '\x1bP$qm\x1b\\']

  it('is answered, but not while another terminal answers', async () => {
    const term = new Terminal({ cols: 20, rows: 5, allowProposedApi: true })
    opened.push(term)
    let quiet = false
    answerNothingWhile(term, () => quiet)
    const answers: string[] = []
    term.onData((data) => answers.push(data))
    const ask = () => new Promise<void>((resolve) => term.write(QUESTIONS.join(''), resolve))

    await ask()
    expect(answers).toHaveLength(QUESTIONS.length)
    quiet = true
    await ask()
    expect(answers).toHaveLength(QUESTIONS.length)
  })
})

describe('finding in a terminal', () => {
  const write = (term: Terminal, text: string) => new Promise<void>((resolve) => term.write(text, resolve))

  it('goes through the matches above the screen, and closes when a program takes the whole screen', async () => {
    vi.stubGlobal('matchMedia', () => ({
      matches: false,
      addListener: () => undefined,
      removeListener: () => undefined,
      addEventListener: () => undefined,
      removeEventListener: () => undefined
    }))
    const term = new Terminal({ cols: 20, rows: 3, scrollback: 100, allowProposedApi: true })
    opened.push(term)
    const box = document.createElement('div')
    document.body.appendChild(box)
    term.open(box)
    const lines = Array.from({ length: 30 }, (_, at) => (at % 10 === 0 ? `Error ${String(at)}` : `line ${String(at)}`))
    await write(term, lines.join('\r\n'))
    const find = createTerminalFind(term)

    // With nothing to draw the bar, as in a child's card, the key is not its.
    expect(find.open()).toBe(false)
    find.subscribe(() => undefined)
    expect(find.open()).toBe(true)
    // The newest first, and it stays in front while more of it is typed.
    find.search('err')
    find.search('error')
    expect(find.results()).toEqual({ at: 2, count: 3 })
    find.step('error', -1)
    expect(find.results().at).toBe(1)
    expect(term.getSelectionPosition()?.start.y).toBe(10)
    find.step('error', 1)
    expect(find.results().at).toBe(2)
    find.search('nowhere')
    expect(find.results().count).toBe(0)

    // Closed, no match stays selected for the next Ctrl+C to copy.
    find.search('error')
    expect(term.hasSelection()).toBe(true)
    find.close()
    expect(term.hasSelection()).toBe(false)
    find.open()

    await write(term, '\x1b[?1049h')
    expect(find.asked()).toBe(0)
    expect(find.open()).toBe(false)
    await write(term, '\x1b[?1049l')
    expect(find.open()).toBe(true)
    find.dispose()
  })
})

/**
 * What `patches/` changes in xterm: a terminal whose element is put in another
 * window goes on there. Each window here runs its frames only when a test says so,
 * and one that has closed never does.
 */
describe('a terminal that moves to another window', () => {
  type Drawn = Window & typeof globalThis
  interface Frames {
    window: Drawn
    pending: Map<number, () => void>
    /** Draws what is asked for, and what that asks for. */
    run: () => void
  }

  const media = (): object => ({ matches: false, addListener: () => undefined, removeListener: () => undefined })

  function framesOf(window: Drawn): Frames {
    const pending = new Map<number, () => void>()
    let last = 0
    vi.spyOn(window, 'requestAnimationFrame').mockImplementation((callback) => {
      pending.set(++last, () => callback(0))
      return last
    })
    vi.spyOn(window, 'cancelAnimationFrame').mockImplementation((id) => void pending.delete(id))
    Object.assign(window, { matchMedia: media })
    return {
      window,
      pending,
      run: () => {
        for (const [id, frame] of [...pending]) if (pending.delete(id)) frame()
      }
    }
  }

  interface Core {
    _selectionService: { onRequestRedraw: (listener: () => void) => void; refresh: () => void }
  }

  function apart() {
    vi.stubGlobal('matchMedia', media)
    const home = framesOf(window)
    const away = framesOf(document.body.appendChild(document.createElement('iframe')).contentWindow as Drawn)
    const term = new Terminal({ cols: 80, rows: 24, allowProposedApi: true })
    opened.push(term)
    const box = document.createElement('div')
    const put = (to: Frames): void => {
      to.window.document.body.appendChild(box)
      term.open(box)
    }
    put(home)
    home.run()
    put(away)
    away.run()
    let renders = 0
    term.onRender(() => renders++)
    return { home, away, term, box, put, renders: () => renders, write: (data: string) => new Promise<void>((done) => term.write(data, done)) }
  }

  afterEach(() => {
    vi.restoreAllMocks()
    vi.useRealTimers()
  })

  it('draws on when it comes home with a frame still to come in the window it left', async () => {
    const { home, away, put, renders, write } = apart()
    await write('one')
    expect(away.pending.size).toBeGreaterThan(0)
    put(home)
    expect(away.pending.size).toBe(0)
    home.run()
    expect(renders()).toBe(1)
    await write('two')
    home.run()
    expect(renders()).toBe(2)
  })

  it('draws its selection on as well', () => {
    const { home, term, put } = apart()
    const selection = (term as unknown as { _core: Core })._core._selectionService
    const redrawn = vi.fn()
    selection.onRequestRedraw(redrawn)
    selection.refresh()
    put(home)
    home.run()
    expect(redrawn).toHaveBeenCalledTimes(1)
    selection.refresh()
    home.run()
    expect(redrawn).toHaveBeenCalledTimes(2)
  })

  it('still ends a frame a program began and never finished', async () => {
    const { home, away, put, renders, write } = apart()
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    const lost = vi.spyOn(away.window, 'setTimeout').mockReturnValue(7 as never)
    const said = write('\x1b[?2026hhalf a frame')
    await vi.advanceTimersByTimeAsync(20)
    await said
    away.run()
    expect(lost).toHaveBeenCalled()
    expect(renders()).toBe(0)
    put(home)
    home.run()
    await vi.advanceTimersByTimeAsync(1000)
    home.run()
    expect(renders()).toBeGreaterThan(0)
  })

  it('hears a drag and the button’s release in the window it is in, and no longer in the one it left', async () => {
    const { home, away, term, box, put, write } = apart()
    await write('\x1b[?1002h\x1b[?1006h')
    const sent: string[] = []
    term.onData((data) => sent.push(data))
    const mouse = (to: EventTarget, type: string, buttons: number): boolean =>
      to.dispatchEvent(new MouseEvent(type, { bubbles: true, button: 0, buttons, clientX: 5, clientY: 5 }))
    const report = vi.spyOn((term as unknown as { _core: { _mouseService: { getMouseReportCoords: () => object } } })._core._mouseService, 'getMouseReportCoords')
    let col = 0
    report.mockImplementation(() => ({ col: ++col, row: 1, x: col, y: 1 }))

    mouse(box.querySelector('.xterm')!, 'mousedown', 1)
    expect(sent).toHaveLength(1)
    put(home)
    mouse(away.window.document, 'mousemove', 1)
    mouse(away.window.document, 'mouseup', 0)
    expect(sent).toHaveLength(1)

    mouse(box.querySelector('.xterm')!, 'mousedown', 1)
    mouse(document, 'mousemove', 1)
    mouse(document, 'mouseup', 0)
    expect(sent).toHaveLength(4)
  })

  /** The add-on needs a GPU, so its cursor is run by itself, from the file the renderer bundles. */
  it.each(['addon-webgl.mjs', 'addon-webgl.js'])('blinks its cursor on, in %s', (file) => {
    const source = readFileSync(join(resolve(import.meta.dirname, '../../../../..'), 'node_modules/@xterm/addon-webgl/lib', file), 'utf8')
    const [cursor] = /class\{constructor\((\w),(\w)\)\{this\._renderCallback=\1[^]*?resume\(\)\{[^}]*\}\}/.exec(source) ?? []
    expect(cursor).toBeDefined()
    interface Cursor {
      isPaused: boolean
      restartBlinkAnimation: () => void
      pause: () => void
      dispose: () => void
    }
    const CursorBlink = new Function(`return ${(cursor ?? '').replace(/=[A-Z]\w*\)/, '=600)')}`)() as new (render: () => void, browser: object) => Cursor
    const timed = () => ({ ...framed(), setTimeout: vi.fn(() => 1), clearTimeout: vi.fn(), setInterval: vi.fn(() => 2), clearInterval: vi.fn() })
    const framed = () => ({ frame: null as (() => void) | null, requestAnimationFrame(this: { frame: unknown }, run: () => void) { this.frame = run; return 3 }, cancelAnimationFrame: vi.fn() })
    const [away, home] = [timed(), timed()]
    let moved: (to: object) => void = () => undefined
    const unheard = vi.fn()
    const browser = { window: away, isFocused: true, onWindowChange: (listener: typeof moved) => ((moved = listener), { dispose: unheard }) }
    const render = vi.fn()
    const blink = new CursorBlink(render, browser)
    blink.restartBlinkAnimation()

    browser.window = home
    moved(home)
    expect(away.clearTimeout).toHaveBeenCalledWith(1)
    expect(away.cancelAnimationFrame).toHaveBeenCalledWith(3)
    expect(home.setTimeout).toHaveBeenCalledTimes(1)
    home.frame?.()
    expect(render).toHaveBeenCalledTimes(1)

    // One that does not blink, as its terminal has no keyboard, starts nothing.
    blink.pause()
    browser.window = away
    moved(away)
    expect(blink.isPaused).toBe(true)
    blink.dispose()
    expect(unheard).toHaveBeenCalled()
  })
})
