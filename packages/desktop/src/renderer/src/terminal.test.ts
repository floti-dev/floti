import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from 'vitest'
import { DEFAULT_SETTINGS } from '@floti/core/types'
import { COPY_REFUSED, PASTE_REFUSED } from '@floti/ui'
import type { ClipboardRead, ClipboardWriteOutcome } from '../../shared/ipc'
import { CLIPBOARD_NOTICE_MS } from './clipboardNotice'
import {
  applyPrefs,
  createTerminal,
  setTerminalLook,
  terminalFontStack,
  TERMINAL_DEFAULTS,
  type TerminalHooks,
  type TerminalHost,
  type TerminalPrefs
} from './terminal'
import { applyTerminalSettings } from './app/termprefs'
import { FakeResizeObserver, FitAddon, layout, Terminal, WebglAddon } from './app/terminal.testkit'

vi.mock('@xterm/xterm', () => import('./app/terminal.testkit'))
vi.mock('@xterm/addon-fit', () => import('./app/terminal.testkit'))
vi.mock('@xterm/addon-unicode11', () => import('./app/terminal.testkit'))
vi.mock('@xterm/addon-webgl', () => import('./app/terminal.testkit'))
vi.mock('@xterm/addon-serialize', () => import('./app/terminal.testkit'))
vi.mock('@xterm/addon-web-links', () => import('./app/terminal.testkit'))

/**
 * `createTerminal` and `applyPrefs`: the preferences a terminal is built with,
 * and the rule that a pty hears about a grid only when there is a real box to
 * fit and the answer changed (SPEC 8.3).
 */

const BUILT_IN_STACK = '"Cascadia Mono", "SF Mono", Menlo, Consolas, ui-monospace, monospace'

/** The window says it is on the given OS, as Chromium's navigator would. */
function runningOn(platform: 'MacIntel' | 'Win32'): void {
  vi.spyOn(Navigator.prototype, 'platform', 'get').mockReturnValue(platform)
}

function hooks(): TerminalHooks & { onResize: Mock<(cols: number, rows: number) => void> } {
  return {
    onInput: vi.fn(),
    onResize: vi.fn<(cols: number, rows: number) => void>(),
    readClipboard: () => Promise.resolve({ text: '' }),
    writeClipboard: () => Promise.resolve('copied' as const),
    openLink: vi.fn()
  }
}

function container(): HTMLDivElement {
  const box = document.createElement('div')
  document.body.appendChild(box)
  return box
}

const latest = (): Terminal => {
  const terminal = Terminal.instances.at(-1)
  if (terminal === undefined) throw new Error('no terminal was created')
  return terminal
}

beforeEach(() => {
  layout.install()
  vi.stubGlobal('ResizeObserver', FakeResizeObserver)
  Terminal.instances = []
  FitAddon.instances = []
})

afterEach(() => {
  document.body.replaceChildren()
  applyTerminalSettings(DEFAULT_SETTINGS)
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('createTerminal preferences', () => {
  it('builds the terminal with the preferences it is handed', () => {
    const prefs: TerminalPrefs = {
      fontFamily: `"Iosevka", ${BUILT_IN_STACK}`,
      fontSize: 18,
      cursorStyle: 'bar',
      cursorBlink: false,
      scrollback: 2500
    }
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks(), prefs)

    expect(latest().options).toMatchObject({
      fontFamily: `"Iosevka", ${BUILT_IN_STACK}`,
      fontSize: 18,
      cursorStyle: 'bar',
      cursorBlink: false,
      scrollback: 2500
    })
  })

  it('draws the cursor of a terminal without the keyboard as an outline, whatever style the user chose', () => {
    for (const cursorStyle of ['block', 'underline', 'bar'] as const) {
      createTerminal(
        container(),
        { cols: 80, rows: 24, fit: false },
        hooks(),
        { ...TERMINAL_DEFAULTS, cursorStyle }
      )
      expect(latest().options).toMatchObject({ cursorStyle, cursorInactiveStyle: 'outline' })
    }
  })

  it('lets Option+drag make a selection over a program that captures the mouse, as a Mac terminal does', () => {
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    expect(latest().options).toMatchObject({ macOptionClickForcesSelection: true })
  })

  it('on macOS keeps Option+click from moving the cursor, which would type arrow keys into the program', () => {
    runningOn('MacIntel')
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    expect(latest().options).toMatchObject({ macOptionClickForcesSelection: true, altClickMovesCursor: false })
  })

  it('off macOS leaves Alt+click moving the cursor, as xterm does by default', () => {
    runningOn('Win32')
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    expect(latest().options).toMatchObject({ altClickMovesCursor: true })
  })

  it('takes the keyboard as it is made, unless it is a card beside a parent that keeps it', () => {
    const focus = vi.spyOn(Terminal.prototype, 'focus')
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    expect(focus).toHaveBeenCalledTimes(1)

    createTerminal(container(), { cols: 80, rows: 24, fit: false, focus: false }, hooks())
    expect(focus).toHaveBeenCalledTimes(1)
  })

  it('draws the outline cursor on a card that was never given the keyboard, without giving it the keyboard', () => {
    const focus = vi.spyOn(Terminal.prototype, 'focus')
    createTerminal(container(), { cols: 80, rows: 24, fit: false, focus: false }, hooks())

    const card = latest()
    expect(focus).not.toHaveBeenCalled()
    expect(card.hasFocus).toBe(false)
    // xterm draws no cursor until its terminal has had the keyboard once.
    expect(card._core.coreService.isCursorInitialized).toBe(true)
    expect(card.refreshed.at(-1)).toEqual([0, 23])
  })

  it('uses the built-in defaults when it is handed none, whatever the settings say', () => {
    // The spike page's call: three arguments. A settings change reaching it
    // would make the fidelity drivers measure a configuration nobody proved.
    applyTerminalSettings({
      ...DEFAULT_SETTINGS,
      terminalFontFamily: 'Iosevka',
      terminalFontSize: 20,
      terminalCursorStyle: 'underline',
      terminalCursorBlink: false,
      terminalScrollback: 500
    })

    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())

    expect(latest().options).toMatchObject({
      fontFamily: BUILT_IN_STACK,
      fontSize: 14,
      cursorStyle: 'block',
      cursorBlink: true,
      scrollback: 10000
    })
  })
})

describe('terminalFontStack', () => {
  it('puts a chosen family in front of the built-in stack, never instead of it', () => {
    expect(terminalFontStack('Fira Code')).toBe(`"Fira Code", ${BUILT_IN_STACK}`)
    expect(terminalFontStack('  JetBrains Mono  ')).toBe(`"JetBrains Mono", ${BUILT_IN_STACK}`)
  })

  it('is the built-in stack when nothing is chosen', () => {
    expect(terminalFontStack(null)).toBe(BUILT_IN_STACK)
    expect(terminalFontStack('')).toBe(BUILT_IN_STACK)
    expect(terminalFontStack('   ')).toBe(BUILT_IN_STACK)
  })

  it('falls back from Cascadia Mono to SF Mono, then Menlo, on a Mac that has no Cascadia', () => {
    const families = terminalFontStack(null)
      .split(',')
      .map((family) => family.trim().replace(/"/g, ''))
    expect(families.slice(0, 3)).toEqual(['Cascadia Mono', 'SF Mono', 'Menlo'])
    expect(families.at(-1)).toBe('monospace')
  })

  it('is the stack the interface falls back to after its own mono, and the one plugin pages draw machine data in', () => {
    const families = (stack: string): string[] => stack.split(',').map((family) => family.trim().replace(/['"]/g, ''))
    const declared = (path: string, property: string): string => {
      const match = new RegExp(`${property}:\\s*([^;]+);`).exec(readFileSync(join(import.meta.dirname, path), 'utf8'))
      if (match === null) throw new Error(`${property} is not declared in ${path}`)
      return match[1]!
    }
    const terminal = families(terminalFontStack(null))
    expect(families(declared('../../../../ui/src/styles/theme.css', '--font-mono'))).toEqual(['Geist Mono', ...terminal])
    expect(families(declared('../plugin-runtime/floti.css', '--floti-font-mono'))).toEqual(terminal)
  })
})

describe('a terminal’s keys', () => {
  async function terminalOn(platform: 'MacIntel' | 'Win32'): Promise<{
    term: Terminal
    h: ReturnType<typeof hooks> & { writeClipboard: Mock<(text: string) => Promise<ClipboardWriteOutcome>> }
  }> {
    runningOn(platform)
    const h = {
      ...hooks(),
      readClipboard: () => Promise.resolve({ text: 'pasted' }),
      writeClipboard: vi.fn<(text: string) => Promise<ClipboardWriteOutcome>>(() => Promise.resolve('copied'))
    }
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, h)
    await Promise.resolve()
    return { term: latest(), h }
  }

  it('on macOS Ctrl+C reaches the program, even over a selection, and Ctrl+V is the program’s too', async () => {
    const { term, h } = await terminalOn('MacIntel')
    term.selection = 'some output'
    expect(term.press({ key: 'c', code: 'KeyC', ctrlKey: true })).toBe(true)
    expect(term.press({ key: 'v', code: 'KeyV', ctrlKey: true })).toBe(true)
    expect(term.press({ key: 'l', code: 'KeyL', ctrlKey: true })).toBe(true)
    expect(h.writeClipboard).not.toHaveBeenCalled()
    expect(term.pasted).toEqual([])
  })

  it('on macOS Cmd+C copies the selection and Cmd+V pastes, each once', async () => {
    const { term, h } = await terminalOn('MacIntel')
    term.selection = 'some output'
    expect(term.press({ key: 'c', code: 'KeyC', metaKey: true })).toBe(false)
    expect(h.writeClipboard).toHaveBeenCalledWith('some output')
    expect(term.hasSelection()).toBe(false)
    // Nothing selected: spent, so the menu's Copy cannot copy a stale textarea.
    expect(term.press({ key: 'c', code: 'KeyC', metaKey: true })).toBe(false)
    expect(h.writeClipboard).toHaveBeenCalledTimes(1)
    expect(term.press({ key: 'v', code: 'KeyV', metaKey: true })).toBe(false)
    await vi.waitFor(() => expect(term.pasted).toEqual(['pasted']))
  })

  it('on Windows Ctrl+C interrupts without a selection and copies with one, as today', async () => {
    const { term, h } = await terminalOn('Win32')
    expect(term.press({ key: 'c', code: 'KeyC', ctrlKey: true })).toBe(true)
    term.selection = 'some output'
    expect(term.press({ key: 'c', code: 'KeyC', ctrlKey: true })).toBe(false)
    expect(h.writeClipboard).toHaveBeenCalledWith('some output')
    // Cmd is the Windows key there, and not the clipboard's.
    term.selection = 'again'
    expect(term.press({ key: 'c', code: 'KeyC', metaKey: true })).toBe(true)
  })

  /**
   * Another program's paste: it puts its text on the clipboard, injects the
   * paste chord with a virtual-key code and no scan code (so `code` is empty),
   * and puts the old clipboard back straight after. The read is asked for in
   * the keystroke, as `clipboard:read` is, so it sees the text the chord was
   * for.
   */
  function clipboardSwap(): { h: ReturnType<typeof hooks>; board: { text: string } } {
    const board = { text: 'what was copied before' }
    const h = {
      ...hooks(),
      readClipboard: (): Promise<ClipboardRead> => Promise.resolve({ text: board.text })
    }
    return { h, board }
  }

  const injected = { key: 'v', code: '', keyCode: 0x56, ctrlKey: true }

  it('on Windows pastes another program’s clipboard-swap paste once, though its keys carry no code', async () => {
    runningOn('Win32')
    const { h, board } = clipboardSwap()
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, h)
    const term = latest()

    board.text = 'dictated text'
    expect(term.press(injected)).toBe(false)
    board.text = 'what was copied before'

    await vi.waitFor(() => expect(term.pasted).toEqual(['dictated text']))
    expect(h.onInput).not.toHaveBeenCalled()
  })

  it('on Windows takes an injected Ctrl+Shift+V and Ctrl+C as the keys they are', async () => {
    const { term, h } = await terminalOn('Win32')
    expect(term.press({ ...injected, key: 'V', shiftKey: true })).toBe(false)
    await vi.waitFor(() => expect(term.pasted).toEqual(['pasted']))
    term.selection = 'some output'
    expect(term.press({ key: 'c', code: '', keyCode: 0x43, ctrlKey: true })).toBe(false)
    expect(h.writeClipboard).toHaveBeenCalledWith('some output')
  })

  it('matches a key that has a code on the code alone, so another layout’s letters change nothing', async () => {
    const { term } = await terminalOn('Win32')
    // Dvorak's V sits where QWERTY has the period: its keyCode is V's, its code is not.
    expect(term.press({ key: 'v', code: 'Period', keyCode: 0x56, ctrlKey: true })).toBe(true)
    expect(term.pasted).toEqual([])
  })

  it('on macOS pastes an injected Cmd+V once', async () => {
    const { term } = await terminalOn('MacIntel')
    expect(term.press({ key: 'v', code: '', keyCode: 0x56, metaKey: true })).toBe(false)
    await vi.waitFor(() => expect(term.pasted).toEqual(['pasted']))
  })
})

describe('a clipboard that refuses', () => {
  /** A Windows terminal whose clipboard answers as given, on stepped time. */
  function terminalWith(clipboard: {
    read?: ClipboardRead
    write?: ClipboardWriteOutcome
  }): { term: Terminal; box: HTMLDivElement; notice: () => HTMLElement | null } {
    vi.useFakeTimers()
    runningOn('Win32')
    const box = container()
    createTerminal(box, { cols: 80, rows: 24, fit: false }, {
      ...hooks(),
      readClipboard: () => Promise.resolve(clipboard.read ?? { text: '' }),
      writeClipboard: () => Promise.resolve(clipboard.write ?? 'copied')
    })
    return { term: latest(), box, notice: () => box.querySelector<HTMLElement>('[role="status"]') }
  }

  afterEach(() => {
    vi.useRealTimers()
  })

  it('says in the pane that a copy was refused, and the notice leaves by itself', async () => {
    const { term, notice } = terminalWith({ write: 'refused' })
    term.selection = 'some output'
    expect(term.press({ key: 'c', code: 'KeyC', ctrlKey: true })).toBe(false)
    await vi.advanceTimersByTimeAsync(0)
    expect(notice()?.textContent).toBe(COPY_REFUSED)

    await vi.advanceTimersByTimeAsync(CLIPBOARD_NOTICE_MS - 1)
    expect(notice()).not.toBeNull()
    await vi.advanceTimersByTimeAsync(1)
    expect(notice()).toBeNull()
  })

  it('keeps one notice for a second refusal, and starts its time again', async () => {
    const { term, box, notice } = terminalWith({ write: 'refused' })
    term.selection = 'one'
    term.press({ key: 'c', code: 'KeyC', ctrlKey: true, shiftKey: true })
    await vi.advanceTimersByTimeAsync(CLIPBOARD_NOTICE_MS - 1)
    term.selection = 'two'
    term.press({ key: 'c', code: 'KeyC', ctrlKey: true, shiftKey: true })
    await vi.advanceTimersByTimeAsync(CLIPBOARD_NOTICE_MS - 1)
    expect(box.querySelectorAll('[role="status"]')).toHaveLength(1)
    expect(notice()).not.toBeNull()
    await vi.advanceTimersByTimeAsync(1)
    expect(notice()).toBeNull()
  })

  it('says nothing for a copy that landed, or one a later copy replaced', async () => {
    for (const write of ['copied', 'superseded'] as const) {
      const { term, notice } = terminalWith({ write })
      term.selection = 'some output'
      term.press({ key: 'c', code: 'KeyC', ctrlKey: true })
      await vi.advanceTimersByTimeAsync(0)
      expect(notice()).toBeNull()
      document.body.replaceChildren()
    }
  })

  it('says a refused paste in the pane and pastes nothing', async () => {
    const { term, notice } = terminalWith({ read: { refused: true } })
    expect(term.press({ key: 'v', code: 'KeyV', ctrlKey: true })).toBe(false)
    await vi.advanceTimersByTimeAsync(0)
    expect(notice()?.textContent).toBe(PASTE_REFUSED)
    expect(term.pasted).toEqual([])
  })

  it('pastes what it read once, and says nothing', async () => {
    const { term, notice } = terminalWith({ read: { text: 'pasted' } })
    term.press({ key: 'v', code: 'KeyV', ctrlKey: true })
    term.press({ key: 'v', code: 'KeyV', ctrlKey: true, shiftKey: true })
    await vi.advanceTimersByTimeAsync(0)
    expect(term.pasted).toEqual(['pasted', 'pasted'])
    expect(notice()).toBeNull()
  })
})

describe('a program’s own copy, OSC 52', () => {
  const OSC_CLIPBOARD = 52
  const base64 = (text: string): string => btoa(String.fromCharCode(...new TextEncoder().encode(text)))

  /**
   * A terminal in this window, and what reached its clipboard. It holds the
   * keyboard unless `keyboard` is false, and the window has focus unless
   * `focused` is false.
   */
  function terminal(
    opts: { programClipboard?: boolean; focused?: boolean; keyboard?: boolean; write?: ClipboardWriteOutcome } = {}
  ): {
    term: Terminal
    box: HTMLDivElement
    writes: Mock<(text: string) => Promise<ClipboardWriteOutcome>>
    sent: Mock<(data: string) => void>
    host: ReturnType<typeof createTerminal>
  } {
    vi.spyOn(document, 'hasFocus').mockReturnValue(opts.focused ?? true)
    const box = container()
    const writes = vi.fn<(text: string) => Promise<ClipboardWriteOutcome>>(() =>
      Promise.resolve(opts.write ?? 'copied')
    )
    const sent = vi.fn<(data: string) => void>()
    const host = createTerminal(
      box,
      { cols: 80, rows: 24, fit: false, focus: opts.keyboard ?? true, programClipboard: opts.programClipboard ?? true },
      { ...hooks(), onInput: sent, writeClipboard: writes }
    )
    return { term: latest(), box, writes, sent, host }
  }

  it('puts a write’s decoded text on this client’s clipboard, through the hook a copy uses', () => {
    const { term, writes } = terminal()
    expect(term.osc(OSC_CLIPBOARD, `c;${base64('copied in the TUI ✓')}`)).toBe(true)
    expect(writes.mock.calls).toEqual([['copied in the TUI ✓']])
  })

  it('answers a read request with nothing, and writes nothing for one', () => {
    const { term, writes, sent } = terminal()
    expect(term.osc(OSC_CLIPBOARD, 'c;?')).toBe(true)
    expect(writes).not.toHaveBeenCalled()
    expect(sent).not.toHaveBeenCalled()
  })

  it('writes nothing for malformed base64, and still keeps it off the screen', () => {
    const { term, writes } = terminal()
    expect(term.osc(OSC_CLIPBOARD, 'c;not base64!')).toBe(true)
    expect(term.osc(OSC_CLIPBOARD, 'c;YWJjZ')).toBe(true)
    expect(writes).not.toHaveBeenCalled()
  })

  it('writes nothing while this window does not have focus, so a client nobody is using keeps its clipboard', () => {
    const { term, writes } = terminal({ focused: false })
    expect(term.osc(OSC_CLIPBOARD, `c;${base64('from another device')}`)).toBe(true)
    expect(writes).not.toHaveBeenCalled()
  })

  it('writes nothing from a terminal without the keyboard in a focused window, such as a tab behind or a child’s card', () => {
    const { term, writes } = terminal({ keyboard: false })
    expect(term.osc(OSC_CLIPBOARD, `c;${base64('from the card')}`)).toBe(true)
    expect(writes).not.toHaveBeenCalled()

    // Another terminal has taken the keyboard from one that had it.
    const front = terminal()
    terminal()
    expect(front.term.osc(OSC_CLIPBOARD, `c;${base64('from the tab behind')}`)).toBe(true)
    expect(front.writes).not.toHaveBeenCalled()
  })

  it('says in the pane that a refused write was refused, as a copy does', async () => {
    const { term, box } = terminal({ write: 'refused' })
    term.osc(OSC_CLIPBOARD, `c;${base64('text')}`)
    await vi.waitFor(() => expect(box.querySelector('[role="status"]')?.textContent).toBe(COPY_REFUSED))
  })

  it('is not answered by a terminal that does not take input here, such as a peek', () => {
    const { term, writes } = terminal({ programClipboard: false })
    expect(term.osc(OSC_CLIPBOARD, `c;${base64('text')}`)).toBe(false)
    expect(writes).not.toHaveBeenCalled()
  })

  it('stops answering once the terminal is disposed', () => {
    const { term, writes, host } = terminal()
    host.dispose()
    expect(term.osc(OSC_CLIPBOARD, `c;${base64('text')}`)).toBe(false)
    expect(writes).not.toHaveBeenCalled()
  })
})

describe('fitting a terminal to its pane', () => {
  it('never fits a hidden 0x0 pane, and reports the grid once it has a box', () => {
    const box = container()
    layout.set(box, { width: 0, height: 0 })
    const h = hooks()
    createTerminal(box, { cols: 100, rows: 30, fit: true }, h)

    FakeResizeObserver.notifyAll()
    expect(FitAddon.instances[0]?.fits).toBe(0)
    expect(h.onResize).not.toHaveBeenCalled()

    // 700x350 at 14px is 100 cells of 7px by 20 rows of 17.5px.
    layout.set(box, { width: 700, height: 350 })
    FakeResizeObserver.notifyAll()
    expect(h.onResize.mock.calls).toEqual([[100, 20]])
  })

  it('tells the pty only when the grid actually changed', () => {
    const box = container()
    layout.set(box, { width: 700, height: 350 })
    const h = hooks()
    createTerminal(box, { cols: 100, rows: 30, fit: true }, h)
    expect(h.onResize.mock.calls).toEqual([[100, 20]])

    FakeResizeObserver.notifyAll()
    layout.set(box, { width: 703, height: 351 })
    FakeResizeObserver.notifyAll()
    expect(h.onResize).toHaveBeenCalledTimes(1)

    layout.set(box, { width: 1400, height: 350 })
    FakeResizeObserver.notifyAll()
    expect(h.onResize.mock.calls).toEqual([[100, 20], [200, 20]])
  })

  it('takes the size its program draws for while hidden, and says its own once shown, though it had said it before', () => {
    const box = container()
    layout.set(box, { width: 700, height: 350 })
    const h = hooks()
    const host = createTerminal(box, { cols: 100, rows: 30, fit: true }, h)
    expect(h.onResize.mock.calls).toEqual([[100, 20]])

    layout.set(box, { width: 0, height: 0 })
    host.drawnAt({ cols: 180, rows: 50 })
    expect([host.term.cols, host.term.rows]).toEqual([180, 50])
    expect(h.onResize).toHaveBeenCalledTimes(1)

    layout.set(box, { width: 700, height: 350 })
    FakeResizeObserver.notifyAll()
    expect(h.onResize.mock.calls).toEqual([[100, 20], [100, 20]])
  })

  it('keeps the size of its pane while it is on screen, whatever its program drew for', () => {
    const box = container()
    layout.set(box, { width: 700, height: 350 })
    const host = createTerminal(box, { cols: 100, rows: 30, fit: true }, hooks())
    host.drawnAt({ cols: 180, rows: 50 })
    expect([host.term.cols, host.term.rows]).toEqual([100, 20])
  })

  describe('on a host that says the size in order with the output', () => {
    const told = (cols: number, rows: number, fresh = false) => ({ cols, rows, follow: { answers: true, fresh } })
    beforeEach(() => vi.useFakeTimers())
    afterEach(() => vi.useRealTimers())

    /** A terminal on screen in a pane that fits 100 by 20, which its host has given it. */
    function shown() {
      const box = container()
      layout.set(box, { width: 700, height: 350 })
      const h = { ...hooks(), onTakeSize: vi.fn() }
      const host = createTerminal(box, { cols: 100, rows: 30, fit: true }, h)
      host.drawnAt(told(100, 20, true))
      const size = () => [host.term.cols, host.term.rows]
      return { box, h, host, size }
    }

    it('has a phone’s size as it is, in letters that fit it in the pane, and its own again when the host says so', () => {
      const { host, h, size } = shown()
      const heard = vi.fn()
      host.onElsewhere(heard)
      host.drawnAt(told(45, 50))
      expect(size()).toEqual([45, 50])
      expect(host.elsewhere()).toBe(true)
      // 50 rows in 350px: 7px a row, which 5px letters give and 6px do not.
      expect(host.term.options.fontSize).toBe(5)

      host.drawnAt(told(100, 20))
      expect(size()).toEqual([100, 20])
      expect(host.elsewhere()).toBe(false)
      expect(host.term.options.fontSize).toBe(14)
      expect(heard).toHaveBeenCalledTimes(2)
      expect(h.onResize).toHaveBeenCalledTimes(1)
    })

    it('keeps the bottom of a screen too tall for the smallest letters in view, and scrolls the pane to the rest', () => {
      const { box, host } = shown()
      let at = 0
      Object.defineProperties(box, {
        clientHeight: { value: 350 },
        scrollHeight: { value: 625 },
        scrollTop: { get: () => at, set: (to: number) => (at = Math.min(to, 625 - 350)) }
      })
      const wheel = (deltaY: number) => {
        const event = new WheelEvent('wheel', { deltaY, bubbles: true, cancelable: true })
        host.term.element!.querySelector('.xterm-screen')!.dispatchEvent(event)
        box.dispatchEvent(new Event('scroll'))
        return event.defaultPrevented
      }
      // 100 rows of 6.25px, in 350px.
      host.drawnAt(told(45, 100))
      expect(host.term.options.fontSize).toBe(5)
      expect([box.style.overflow, at]).toEqual(['auto', 275])

      expect(wheel(-200)).toBe(true)
      expect(at).toBe(75)
      latest().draw(625)
      expect(at).toBe(75)
      // At the pane's end the wheel is the terminal's.
      expect(wheel(400)).toBe(true)
      expect(wheel(100)).toBe(false)
      expect(at).toBe(275)

      host.drawnAt(told(100, 20))
      expect(box.style.overflow).toBe('')
    })

    it('keeps its letters where the other device’s size fits the pane as it is', () => {
      const { host } = shown()
      host.drawnAt(told(45, 20))
      expect(host.elsewhere()).toBe(true)
      expect(host.term.options.fontSize).toBe(14)
    })

    it('says what fits its pane while another device has the size, and draws that only once the host does', () => {
      const { box, host, h, size } = shown()
      host.drawnAt(told(45, 20))
      layout.set(box, { width: 1400, height: 350 })
      FakeResizeObserver.notifyAll()
      expect(h.onResize).toHaveBeenLastCalledWith(200, 20)
      expect(size()).toEqual([45, 20])
    })

    it('does not take its own size on its way to the host for another device’s', () => {
      const { box, host, size } = shown()
      layout.set(box, { width: 1400, height: 350 })
      FakeResizeObserver.notifyAll()
      expect(size()).toEqual([100, 20])
      expect(host.elsewhere()).toBe(false)
      host.drawnAt(told(200, 20))
      vi.runAllTimers()
      expect(host.elsewhere()).toBe(false)
      expect(size()).toEqual([200, 20])
    })

    it('takes a size it was refused for another device’s once the host has had its time', () => {
      const { box, host } = shown()
      layout.set(box, { width: 1400, height: 350 })
      FakeResizeObserver.notifyAll()
      vi.runAllTimers()
      expect(host.elsewhere()).toBe(true)
    })

    it('asks for the size of its pane back', () => {
      const { host, h } = shown()
      host.drawnAt(told(45, 20))
      host.takeSize()
      expect(h.onTakeSize).toHaveBeenCalledWith(100, 20)
      expect(host.elsewhere()).toBe(false)
      host.drawnAt(told(100, 20))
      vi.runAllTimers()
      expect(host.elsewhere()).toBe(false)
    })

    it('follows the host behind another tab, and says its own size again when it comes to the front', () => {
      const { box, host, h, size } = shown()
      layout.set(box, { width: 0, height: 0 })
      FakeResizeObserver.notifyAll()
      host.drawnAt(told(45, 50))
      expect(size()).toEqual([45, 50])
      expect(h.onResize).toHaveBeenCalledTimes(1)

      layout.set(box, { width: 700, height: 350 })
      host.refit()
      expect(h.onResize.mock.calls).toEqual([[100, 20], [100, 20]])
    })

    it('is emptied before a screen drawn afresh, and not for a change of size', () => {
      const { host } = shown()
      expect(latest().resets).toBe(1)
      host.drawnAt(told(45, 50))
      expect(latest().resets).toBe(1)
    })
  })

  it('stops observing the pane when it is disposed', () => {
    const box = container()
    layout.set(box, { width: 700, height: 350 })
    const h = hooks()
    const host = createTerminal(box, { cols: 100, rows: 30, fit: true }, h)

    host.dispose()
    layout.set(box, { width: 1400, height: 350 })
    FakeResizeObserver.notifyAll()

    expect(latest().disposed).toBe(true)
    expect(h.onResize).toHaveBeenCalledTimes(1)
  })
})

describe('a terminal’s scrollbar', () => {
  // A tab opened behind another: fitted from 30 rows of 17px to 63 as it comes
  // to the front, while xterm still holds its renderer's resize because it has
  // not seen the screen on show. xterm's viewport sized its bar for the old
  // 510px screen, and a 1071px screen holding nothing above it showed a thumb
  // that dragged nowhere.
  it('is sized for the screen xterm draws, once a terminal held off screen comes on', () => {
    const box = container()
    layout.set(box, { width: 0, height: 0 })
    createTerminal(box, { cols: 100, rows: 30, fit: true }, hooks())
    const term = latest()
    term.draw(510)
    expect(term._core._viewport.scrollbarHeight).toBe(510)

    layout.set(box, { width: 1000, height: 1071 })
    FakeResizeObserver.notifyAll()
    term.draw(1071)
    expect(term._core._viewport.scrollbarHeight).toBe(1071)
  })

  it('asks xterm to size it again only when the screen drawn is a new height', () => {
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    const term = latest()
    term.draw(408)
    term.draw(408)
    term.draw(408)
    expect(term._core._viewport.syncs).toBe(1)
    term.draw(425)
    expect(term._core._viewport.syncs).toBe(2)
  })

  it('stops following the screen once the terminal is disposed', () => {
    const host = createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    const term = latest()
    term.draw(408)
    host.dispose()
    term.draw(816)
    expect(term._core._viewport.scrollbarHeight).toBe(408)
  })
})

describe('applyPrefs', () => {
  const PREFS: TerminalPrefs = {
    fontFamily: BUILT_IN_STACK,
    fontSize: 14,
    cursorStyle: 'block',
    cursorBlink: true,
    scrollback: 10000
  }

  function visible(): { host: ReturnType<typeof createTerminal>; h: ReturnType<typeof hooks> } {
    const box = container()
    layout.set(box, { width: 700, height: 350 })
    const h = hooks()
    const host = createTerminal(box, { cols: 100, rows: 30, fit: true }, h, PREFS)
    return { host, h }
  }

  it('re-reports the grid when the font size changes', () => {
    const { host, h } = visible()

    applyPrefs(host, { ...PREFS, fontSize: 20 })

    expect(latest().options['fontSize']).toBe(20)
    // 700x350 at 20px is 70 cells of 10px by 14 rows of 25px.
    expect(h.onResize.mock.calls).toEqual([[100, 20], [70, 14]])
  })

  it('applies cursor, blink and scrollback changes without resizing the pty', () => {
    const { host, h } = visible()

    applyPrefs(host, { ...PREFS, cursorStyle: 'underline', cursorBlink: false, scrollback: 500 })

    expect(latest().options).toMatchObject({ cursorStyle: 'underline', cursorBlink: false, scrollback: 500 })
    expect(h.onResize).toHaveBeenCalledTimes(1)
  })

  it('does not make the cursor of an ended terminal blink again', () => {
    const { host } = visible()
    host.term.options.cursorBlink = false
    host.term.options.disableStdin = true

    applyPrefs(host, { ...PREFS, cursorBlink: true, fontSize: 16 })

    expect(latest().options['cursorBlink']).toBe(false)
    expect(latest().options['fontSize']).toBe(16)
  })
})

describe('setTerminalLook', () => {
  afterEach(() => setTerminalLook(null))

  it('gives every terminal, open or opened next, the theme’s ground and text and keeps its sixteen colours', () => {
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    const open = latest()
    const fixed = open.options['theme'] as Record<string, string>
    setTerminalLook({ ground: '#0b0b0b', fg: '#ededed', cursor: '#ffffff', selection: 'rgb(255 255 255 / 0.2)' })
    const themed = {
      ...fixed,
      background: '#0b0b0b',
      foreground: '#ededed',
      cursor: '#ffffff',
      cursorAccent: '#0b0b0b',
      selectionBackground: '#ffffff33'
    }
    expect(open.options['theme']).toEqual(themed)
    createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    expect(latest().options['theme']).toEqual(themed)

    setTerminalLook(null)
    expect(open.options['theme']).toEqual(fixed)
  })
})

describe('the terminals drawing with WebGL', () => {
  const made: TerminalHost[] = []
  const LIMIT = 12

  const open = (shown: boolean): { host: TerminalHost; show: (shown: boolean) => void } => {
    const box = container()
    const show = (on: boolean): void => {
      layout.set(box, on ? { width: 700, height: 350 } : { width: 0, height: 0 })
      FakeResizeObserver.notifyAll()
    }
    show(shown)
    const host = createTerminal(box, { cols: 100, rows: 30, fit: true }, hooks())
    made.push(host)
    return { host, show }
  }

  afterEach(() => {
    for (const host of made.splice(0)) host.dispose()
  })

  it('leave out one that has never been on screen, until it is', () => {
    const tab = open(false)
    expect(tab.host.rendererKind).toBe('dom')
    tab.show(true)
    expect(tab.host.rendererKind).toBe('webgl')
  })

  it('stay within what Chromium keeps alive: the hidden one shown longest ago gives its place up, and has one again when shown', () => {
    const tabs = Array.from({ length: LIMIT }, () => {
      const tab = open(true)
      tab.show(false)
      return tab
    })
    expect(tabs.every((tab) => tab.host.rendererKind === 'webgl')).toBe(true)
    tabs[0]!.show(true)
    tabs[0]!.show(false)

    const next = open(true)
    expect(next.host.rendererKind).toBe('webgl')
    expect(tabs.map((tab) => tab.host.rendererKind).indexOf('dom')).toBe(1)
    expect(tabs.filter((tab) => tab.host.rendererKind === 'dom')).toHaveLength(1)

    tabs[1]!.show(true)
    expect(tabs[1]!.host.rendererKind).toBe('webgl')
    expect(tabs[2]!.host.rendererKind).toBe('dom')
  })

  it('never take the place of one on screen', () => {
    const tabs = Array.from({ length: LIMIT }, () => open(true))
    const extra = open(true)
    expect(tabs.every((tab) => tab.host.rendererKind === 'webgl')).toBe(true)
    expect(extra.host.rendererKind).toBe('dom')

    tabs[3]!.show(false)
    extra.show(true)
    expect(extra.host.rendererKind).toBe('webgl')
  })
})

describe('a lost GL context', () => {
  beforeEach(() => {
    WebglAddon.instances = []
    WebglAddon.failingLoads = 0
  })

  const webgl = (index: number): WebglAddon => {
    const addon = WebglAddon.instances[index]
    if (addon === undefined) throw new Error(`no WebGL renderer ${String(index)} was made`)
    return addon
  }

  it('tries a fresh WebGL renderer once, then stays on the DOM renderer for good', () => {
    const host = createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    expect(host.rendererKind).toBe('webgl')

    webgl(0).loseContext()
    expect(webgl(0).disposed).toBe(true)
    expect(WebglAddon.instances).toHaveLength(2)
    expect(host.rendererKind).toBe('webgl')

    webgl(1).loseContext()
    expect(webgl(1).disposed).toBe(true)
    expect(WebglAddon.instances).toHaveLength(2)
    expect(host.rendererKind).toBe('dom')
  })

  it('stays on the DOM renderer when the fresh WebGL renderer cannot be made', () => {
    const host = createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    WebglAddon.failingLoads = 1

    webgl(0).loseContext()

    expect(WebglAddon.instances).toHaveLength(2)
    expect(host.rendererKind).toBe('dom')
  })

  it('fits its pane again on the renderer that took over, whose cell is another size', () => {
    const box = container()
    layout.set(box, { width: 700, height: 350 })
    createTerminal(box, { cols: 100, rows: 30, fit: true }, hooks())
    const fits = FitAddon.instances[0]!.fits
    webgl(0).loseContext()
    webgl(1).loseContext()
    expect(FitAddon.instances[0]!.fits).toBeGreaterThan(fits + 1)
  })

  it('clears the atlas of the renderer it has now when repainted', () => {
    const host = createTerminal(container(), { cols: 80, rows: 24, fit: false }, hooks())
    webgl(0).loseContext()

    host.repaint()

    expect(webgl(0).atlasClears).toBe(0)
    expect(webgl(1).atlasClears).toBe(1)
    expect(latest().refreshed.at(-1)).toEqual([0, 23])
  })
})
