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

  it('lives in the window its element moved to once it is opened again (`patches/`)', () => {
    const frame = document.body.appendChild(document.createElement('iframe'))
    const other = frame.contentWindow as Window & typeof globalThis
    const media = (): object => ({ matches: false, addListener: () => undefined, removeListener: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined })
    vi.stubGlobal('matchMedia', media)
    Object.assign(other, { matchMedia: media })
    const term = new Terminal({ cols: 80, rows: 24 })
    opened.push(term)
    const box = document.body.appendChild(document.createElement('div'))
    term.open(box)
    other.document.body.appendChild(box)
    term.open(box)
    const core = (term as unknown as { _core: { _document: Document; _coreBrowserService: { window: Window } } })._core
    // Where a drag and the button's release are listened for.
    expect(core._document).toBe(other.document)
    expect(core._coreBrowserService.window).toBe(other)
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
