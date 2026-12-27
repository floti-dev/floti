import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import { Unicode11Addon } from '@xterm/addon-unicode11'
import { WebglAddon } from '@xterm/addon-webgl'
import { SerializeAddon } from '@xterm/addon-serialize'
import '@xterm/xterm/css/xterm.css'
import { isMac } from '@floti/ui'
import { parseColor, type TerminalLook } from '@floti/core/types'
import type { TerminalGrid } from '../../shared/host/streams'
import type { ClipboardRead, ClipboardWriteOutcome } from '../../shared/ipc'
import type { TermCreateOptions } from '../../shared/protocol'
import { copyToClipboard, readForPaste } from './clipboardNotice'
import { attachProgramClipboard } from './programClipboard'
import { attachLinks, followLinkChord } from './terminalLinks'
import { answerNothingWhile } from './terminalAnswers'
import { createTerminalFind, type TerminalFind } from './terminalFind'
import './terminalText.css'

/**
 * A 24-bit theme. Every entry is an exact hex triple so that a screenshot can
 * be checked pixel-for-pixel: if the compositor or the renderer quantised
 * anything, these values would not survive.
 */
const THEME = {
  background: '#11121a',
  foreground: '#c9d1d9',
  cursor: '#f0c674',
  cursorAccent: '#11121a',
  selectionBackground: '#2b4a6f',
  black: '#1c1e26',
  red: '#e06c75',
  green: '#98c379',
  yellow: '#e5c07b',
  blue: '#61afef',
  magenta: '#c678dd',
  cyan: '#56b6c2',
  white: '#abb2bf',
  brightBlack: '#5c6370',
  brightRed: '#ff7b86',
  brightGreen: '#b5e890',
  brightYellow: '#ffd68a',
  brightBlue: '#7cc4ff',
  brightMagenta: '#dd93f0',
  brightCyan: '#6fd3e0',
  brightWhite: '#ffffff'
}

/**
 * The theme of every terminal: `THEME`, or its sixteen colours on the ground
 * the theme on screen gives (`terminalLook` in core). The spike page never
 * says a look, so what it measures stays `THEME`.
 */
let terminalTheme: typeof THEME = THEME

/** `#rrggbbaa`, the one spelling of a see-through colour xterm reads. */
function hexOf(color: string): string {
  const parsed = parseColor(color)
  if (parsed === null) throw new Error(`${color} is not a colour`)
  const part = (value: number): string => Math.round(value).toString(16).padStart(2, '0')
  return `#${part(parsed.r)}${part(parsed.g)}${part(parsed.b)}${part(parsed.a * 255)}`
}

/** Draws every terminal in the window on this look, or on the fixed one for null. */
export function setTerminalLook(look: TerminalLook | null): void {
  terminalTheme =
    look === null
      ? THEME
      : {
          ...THEME,
          background: look.ground,
          foreground: look.fg,
          cursor: look.cursor,
          cursorAccent: look.ground,
          selectionBackground: hexOf(look.selection)
        }
  for (const host of liveTerminals) host.term.options.theme = terminalTheme
}

/**
 * The pane's font metrics, in one place because two things need them: the
 * terminal itself, and the estimate of how many cells fit in a pane that does
 * not have a terminal in it yet (see `estimateGrid`).
 */
export const TERMINAL_FONT = {
  // Cascadia Mono where it is installed - every Windows 11 machine - and SF
  // Mono, then Menlo, on a Mac, which has no Cascadia. The same order as the
  // interface's `--font-mono` (theme.css).
  family: '"Cascadia Mono", "SF Mono", Menlo, Consolas, ui-monospace, monospace',
  size: 14,
  lineHeight: 1.0
} as const

/**
 * Everything about a terminal a person is allowed to change.
 *
 * Passed in rather than read from a module-level store, and that is the whole
 * routing rule in one signature: the app hands its effective preferences down
 * from `settings:changed`, and the spike page - which calls `createTerminal`
 * with three arguments - gets `TERMINAL_DEFAULTS` and cannot be reached by a
 * setting even by accident. `pnpm fidelity` and `pnpm claude-check` measure
 * that page, so their numbers stay a statement about the proven configuration.
 */
export interface TerminalPrefs {
  /** A resolved CSS font stack, not a single family. See `terminalFontStack`. */
  fontFamily: string
  fontSize: number
  cursorStyle: 'block' | 'underline' | 'bar'
  cursorBlink: boolean
  scrollback: number
}

/** What a terminal is when nobody has changed anything. Spike C's values. */
export const TERMINAL_DEFAULTS: TerminalPrefs = {
  fontFamily: TERMINAL_FONT.family,
  fontSize: TERMINAL_FONT.size,
  cursorStyle: 'block',
  cursorBlink: true,
  scrollback: 10000
}

/**
 * The user's family in front of the default stack, never instead of it.
 *
 * A stack is a per-glyph fallback chain, so keeping the default behind whatever
 * was chosen is what makes a bad choice survivable: a font with no box-drawing
 * characters loses its box-drawing characters to Cascadia Mono and keeps its
 * letterforms, instead of turning Claude Code's whole interface into tofu.
 * There is no way to express "replace the stack" from the settings pane, on
 * purpose.
 */
export function terminalFontStack(family: string | null): string {
  const chosen = family?.trim()
  if (chosen === undefined || chosen === '') return TERMINAL_FONT.family
  return `"${chosen}", ${TERMINAL_FONT.family}`
}

/**
 * Push preferences onto a terminal that already exists, and re-measure it.
 *
 * The re-measure is the half that matters. A cell-size change makes the grid
 * wrong for the pane it is in, and `refit` only tells the pty about it when the
 * answer actually changed - which is the right semantics here, because a
 * cursor-style change moves no cells and must not put a SIGWINCH through a
 * running TUI.
 */
export function applyPrefs(host: TerminalHost, prefs: TerminalPrefs): void {
  const options = host.term.options
  options.fontFamily = prefs.fontFamily
  host.setFontSize(prefs.fontSize)
  options.cursorStyle = prefs.cursorStyle
  // A terminal whose process has ended had its cursor stopped and its input
  // disabled deliberately (TerminalPane, pterms.ts). A settings change must not
  // make a dead pane start blinking again.
  if (options.disableStdin !== true) options.cursorBlink = prefs.cursorBlink
  options.scrollback = prefs.scrollback
  host.refit()
}

/**
 * One live terminal, described for a driver.
 *
 * A read-only tap, in the same spirit as `SessionObserver` in `main/sessions.ts`
 * and the picker stand-ins `--packaging-firstrun` passes: the app never calls it. It
 * exists because the terminals live outside React in module registries, so a
 * check driving the real window has no other route to them - and "the setting
 * reached every open terminal" is the whole claim a terminal setting makes.
 *
 * `screen` is the measured box of xterm's own screen element, so a driver can
 * divide by `cols`/`rows` and compare the cell size against a measurement it
 * made itself rather than against anything the desktop computed.
 */
export interface TerminalReport {
  key: string
  fontFamily: string
  fontSize: number
  cursorStyle: string
  cursorBlink: boolean
  scrollback: number
  cols: number
  rows: number
  screen: { width: number; height: number } | null
  /** False for a pane React has taken out of the document; it keeps its state. */
  attached: boolean
  /**
   * The rows on screen, as text. xterm paints to a canvas, so this is the only
   * way to read what a terminal shows without a screenshot.
   */
  lines: string[]
  /**
   * The same rows as the program wrote them: a row xterm wrapped because it
   * was wider than the terminal is joined to the row before it, so a long
   * path reads whole however narrow the pane is.
   */
  text: string
}

export function describeTerminal(key: string, host: TerminalHost): TerminalReport {
  const options = host.term.options
  const screen = host.element.querySelector('.xterm-screen')
  const box = screen ? screen.getBoundingClientRect() : null
  return {
    key,
    fontFamily: String(options.fontFamily ?? ''),
    fontSize: Number(options.fontSize ?? 0),
    cursorStyle: String(options.cursorStyle ?? ''),
    cursorBlink: options.cursorBlink === true,
    scrollback: Number(options.scrollback ?? 0),
    cols: host.term.cols,
    rows: host.term.rows,
    screen: box ? { width: box.width, height: box.height } : null,
    attached: host.element.isConnected,
    lines: visibleLines(host.term),
    text: screenText(host.term)
  }
}

/** What `TerminalReport.text` says: the rows on screen with xterm's wraps undone. */
export function screenText(term: Terminal): string {
  const buffer = term.buffer.active
  const end = buffer.viewportY + term.rows
  let text = ''
  for (let y = buffer.viewportY; y < end; y++) {
    const line = buffer.getLine(y)
    if (line === undefined) break
    if (y > buffer.viewportY && !line.isWrapped) text += '\n'
    // A row that runs on into the next keeps its trailing spaces: the wrap
    // may have fallen on a space the program wrote.
    const runsOn = y + 1 < end && buffer.getLine(y + 1)?.isWrapped === true
    text += line.translateToString(!runsOn)
  }
  return text
}

function visibleLines(term: Terminal): string[] {
  const buffer = term.buffer.active
  const lines: string[] = []
  for (let y = buffer.viewportY; y < buffer.viewportY + term.rows; y++) {
    lines.push(buffer.getLine(y)?.translateToString(true) ?? '')
  }
  return lines
}

/** A terminal's size in cells. */
type Grid = Pick<TerminalGrid, 'cols' | 'rows'>
const sameGrid = (a: Grid, b: Grid): boolean => a.cols === b.cols && a.rows === b.rows

/**
 * How long the host has to give a terminal the size it reported before the
 * size it has is taken for another device's. Until then the difference is the
 * report on its way.
 */
const ANSWER_MS = 600

/** The smallest letters another device's size is drawn in, in px. */
const SMALLEST_LETTERS = 5

export interface WheelRecord {
  deltaY: number
  deltaMode: number
  /** The legacy property VS Code's scrollable element actually reads. */
  wheelDeltaY: number | undefined
  target: string
  count: number
}

export interface TerminalHost {
  term: Terminal
  serialize: SerializeAddon
  fit: FitAddon | null
  /** Live, not a snapshot: it flips to 'dom' if the GL context is ever lost. */
  readonly rendererKind: 'webgl' | 'dom'
  element: HTMLElement
  lastWheel: () => WheelRecord | null
  /** Re-measure against the container. Call after the pane becomes visible. */
  refit: () => void
  /**
   * What is written next was drawn for a terminal of this size. A TUI places
   * its rows by the size it was told, and read at any other they wrap and land
   * on each other.
   *
   * Where the host says the size in order with the output (`grid.follow`), the
   * terminal has that size and no other, on screen or not: what fits its pane
   * is only reported, and drawn once the host says so. A size another device
   * asked for is drawn as it is, in smaller letters where the pane has no room
   * for it (`elsewhere`).
   *
   * An older host says it once, ahead of the redraw. Then a pane that is
   * hidden, and so cannot be measured, takes it until it is shown and fitted;
   * one on screen keeps its own size, which its program is told.
   */
  drawnAt: (grid: TerminalGrid) => void
  /** Whether the terminal has another device's size rather than the one that fits its pane. */
  elsewhere: () => boolean
  /** Calls `listener` whenever `elsewhere` changes; returns the stop. */
  onElsewhere: (listener: () => void) => () => void
  /** Finding text in what the terminal keeps. */
  find: TerminalFind
  /** Asks for the size that fits the pane, whoever has it now. */
  takeSize: () => void
  /** The size the letters are drawn at where they need not be smaller. Fit again after it. */
  setFontSize: (size: number) => void
  /**
   * Throws away the WebGL glyph atlas and draws the whole screen again from
   * the buffer. Nothing on the DOM renderer, which keeps no atlas. See
   * `repaintTerminals`.
   */
  repaint: () => void
  /**
   * Its element may have moved to another window: the terminal is opened again
   * in the one it is in now. Called wherever its element is put in a place.
   */
  follow: () => void
  /** Releases the terminal, its addons, and the resize observer. */
  dispose: () => void
}

/**
 * How many terminals draw with WebGL at once. Chromium keeps 16 contexts alive
 * in a page and drops the oldest for the next one, on screen or not, which
 * blanks its terminal for seconds; the rest are left to other users of the page.
 */
const WEBGL_LIMIT = 12

/** A terminal drawing with WebGL. */
interface WebglHolder {
  shown: () => boolean
  release: () => void
}

/** The terminals drawing with WebGL, the one fitted to its pane longest ago first. */
const webglHolders = new Set<WebglHolder>()

/**
 * Gives `holder` a WebGL renderer's place, taking it from the hidden terminal
 * shown longest ago when there is none left. False when every place belongs to
 * a terminal on screen.
 */
function takeWebglPlace(holder: WebglHolder): boolean {
  webglHolders.delete(holder)
  if (webglHolders.size >= WEBGL_LIMIT) {
    const behind = [...webglHolders].find((other) => !other.shown())
    if (behind === undefined) return false
    behind.release()
  }
  webglHolders.add(holder)
  return true
}

/** Every terminal this window has made and not yet disposed, whoever holds it. */
const liveTerminals = new Set<TerminalHost>()

/** Opens again each terminal whose element is in another window now. */
export function followTerminals(): void {
  for (const host of liveTerminals) host.follow()
}

/**
 * Draws every terminal in the window again with a fresh glyph atlas.
 *
 * The WebGL renderer draws each cell from a texture of glyphs it rasterised
 * once, and xterm shares that texture between every terminal with the same
 * font, ratio and colours. Waking from sleep or a change of GPU can spoil the
 * texture without the GL context being lost, which leaves every terminal,
 * new ones included, drawing the wrong glyphs; a resize does not help, because
 * it is handed the same cached atlas. Each terminal clears it here before any
 * of them draws, so the shared texture is rasterised once, from clean, on the
 * next frame.
 */
export function repaintTerminals(): void {
  for (const host of liveTerminals) host.repaint()
}

/** On the page while its terminals draw their text in gray, for the DOM renderer (`terminalText.css`). */
const GRAY_TEXT_CLASS = 'floti-gray-text'

/**
 * Whether the letters of every terminal in the window are smoothed in gray
 * rather than as the system does it. The window's and not a terminal's own:
 * terminals share the glyph textures it changes. No cell changes size, so
 * nothing is fitted again and no program hears of it.
 */
export function setGrayText(on: boolean): void {
  const page = document.documentElement.classList
  if (page.contains(GRAY_TEXT_CLASS) === on) return
  page.toggle(GRAY_TEXT_CLASS, on)
  WebglAddon.grayscaleText = on
  repaintTerminals()
}

export interface TerminalHooks {
  /** Host -> pty. Everything the user types funnels through here. */
  onInput: (data: string) => void
  onResize: (cols: number, rows: number) => void
  /** The user takes the size back from another device (`takeSize`). */
  onTakeSize?: (cols: number, rows: number) => void
  /** `clipboard:read` and `clipboard:write`: a refusal is said in the pane. */
  readClipboard: () => Promise<ClipboardRead>
  writeClipboard: (text: string) => Promise<ClipboardWriteOutcome>
  /** A link the user Ctrl+clicked: an http or https URL. See `attachLinks`. */
  openLink: (url: string) => void
  /** Fired on every keydown that xterm will translate, for latency timing. */
  onKeyDown?: (at: number) => void
}

/**
 * xterm draws no cursor, the outline of a terminal without the keyboard
 * included, until its terminal has had the keyboard once: `isCursorInitialized`
 * is set by the first focus or key and by switching to the alternate screen,
 * and a terminal made in a panel that is not in focus has had none of them.
 * Claude Code draws on the normal screen, so its panel would show no cursor at
 * all until pressed. Setting the flag and drawing again gives it the
 * hollow cursor without taking the keyboard or sending the program a focus
 * report. The flag is xterm's own state with no public setter; an xterm that
 * keeps it elsewhere is left as it is.
 */
function drawCursorWithoutFocus(term: Terminal): void {
  const service = (term as unknown as { _core?: { coreService?: { isCursorInitialized?: unknown } } })._core
    ?.coreService
  if (service === undefined || typeof service.isCursorInitialized !== 'boolean') return
  service.isCursorInitialized = true
  term.refresh(0, term.rows - 1)
}

/**
 * Keeps xterm's scrollbar the size of what it scrolls.
 *
 * xterm's viewport reads the screen's height and the buffer's length into its
 * scrollbar when the buffer resizes, scrolls or switches screens. A terminal
 * fitted while xterm still counts it off screen - a panel opened behind another
 * and fitted as it comes to the front, before xterm's visibility observer has
 * said so - has its renderer's resize held until it is on screen, so the
 * viewport reads the old screen height, and nothing it listens to comes after.
 * That leaves a thumb drawn over a screen with nothing above it, which drags
 * nowhere. Here every render that finds the screen a new height asks the
 * viewport to read again. Both are xterm's own objects with no public handle;
 * an xterm that keeps them elsewhere is left as it is.
 */
function keepScrollbarInStep(term: Terminal): { dispose: () => void } {
  interface Internals {
    _renderService?: { dimensions?: { css?: { canvas?: { height?: unknown } } } }
    _viewport?: { queueSync?: unknown }
  }
  const core = (term as unknown as { _core?: Internals })._core
  if (core === undefined) return { dispose: () => undefined }
  let synced: unknown = undefined
  return term.onRender(() => {
    const height = core._renderService?.dimensions?.css?.canvas?.height
    const viewport = core._viewport
    if (typeof height !== 'number' || height === synced) return
    if (viewport === undefined || typeof viewport.queueSync !== 'function') return
    synced = height
    ;(viewport.queueSync as () => void).call(viewport)
  })
}

export function createTerminal(
  container: HTMLElement,
  opts: TermCreateOptions & {
    /** Whether the terminal takes the keyboard as it is made. True unless it says false. */
    focus?: boolean
    /**
     * Whether a program's OSC 52 copy reaches the clipboard (`programClipboard.ts`).
     * Only a terminal that takes input here says true: a session's or a plain
     * terminal.
     */
    programClipboard?: boolean
  },
  hooks: TerminalHooks,
  prefs: TerminalPrefs = TERMINAL_DEFAULTS
): TerminalHost {
  const term = new Terminal({
    cols: opts.cols,
    rows: opts.rows,
    // Unicode 11 widths are proposed API; without this the addon cannot load
    // and emoji fall back to Unicode 6 widths, which mis-measures most of them.
    allowProposedApi: true,
    fontFamily: prefs.fontFamily,
    fontSize: prefs.fontSize,
    lineHeight: TERMINAL_FONT.lineHeight,
    letterSpacing: 0,
    scrollback: prefs.scrollback,
    // Any value above 1 rewrites colours to hit a contrast target. A host that
    // claims to render the TUI faithfully must leave them alone.
    minimumContrastRatio: 1,
    // Likewise: do not promote bold text into the bright palette.
    drawBoldTextInBrightColors: false,
    rescaleOverlappingGlyphs: true,
    cursorBlink: prefs.cursorBlink,
    cursorStyle: prefs.cursorStyle,
    // A terminal without the keyboard draws its cursor as an outline, whatever
    // style the user chose for the one that has it. xterm's own default, set
    // here so terminals that start without focus beside another
    // that keeps it, are known to show a hollow cursor rather than assumed to.
    cursorInactiveStyle: 'outline',
    // A program that captures the mouse gets every drag as mouse reports, so
    // xterm makes no selection and Cmd+C has nothing to copy. Shift forces a
    // native selection on Windows and Linux; on a Mac xterm forces one only
    // with Option and this option, as Terminal.app and iTerm2 do. With it on,
    // xterm makes no block selection on a Mac (`shouldColumnSelect`), so
    // Option+drag there is a plain selection. No effect off a Mac.
    macOptionClickForcesSelection: true,
    // xterm 6.0.0 does not turn Option+click moving the cursor off with the
    // option above: its mouse-up checks only this one. Left on, an Option+click
    // made to start a selection over a mouse-tracking program would type arrow
    // keys into it. Windows and Linux keep xterm's default.
    altClickMovesCursor: !isMac(),
    theme: terminalTheme,
    // Spread rather than `windowsPty: cond ? {...} : undefined`. Same value
    // reaches xterm either way - it tests the property for truthiness - but
    // under `exactOptionalPropertyTypes` an explicit `undefined` is not a legal
    // value for an optional property, and omitting the key is what "no ConPTY
    // quirk handling" actually means.
    ...(opts.windowsBuild
      ? { windowsPty: { backend: 'conpty' as const, buildNumber: opts.windowsBuild } }
      : {})
  })

  const unicode11 = new Unicode11Addon()
  term.loadAddon(unicode11)
  term.unicode.activeVersion = '11'

  const serialize = new SerializeAddon()
  term.loadAddon(serialize)

  let fit: FitAddon | null = null
  if (opts.fit) {
    fit = new FitAddon()
    term.loadAddon(fit)
  }

  term.open(container)
  const scrollbar = keepScrollbarInStep(term)

  // Held in an object rather than a bare `let` because the context-loss
  // handler fires long after `createTerminal` has returned: copying the
  // variable into the returned host would freeze it at 'webgl' and the fallback
  // would never be visible to anything that asks.
  const renderer: { kind: 'webgl' | 'dom'; webgl: WebglAddon | null } = { kind: 'dom', webgl: null }
  /** Whether there is anything to see it on: a terminal behind another panel is 0x0. */
  const shown = (): boolean => {
    if (!fit) return container.isConnected
    const { width, height } = container.getBoundingClientRect()
    return width >= 1 && height >= 1
  }
  const webglHolder: WebglHolder = { shown, release: () => dropWebgl() }
  /** Back to the DOM renderer, which draws nothing while the terminal is hidden. */
  const dropWebgl = (): void => {
    webglHolders.delete(webglHolder)
    const webgl = renderer.webgl
    renderer.kind = 'dom'
    renderer.webgl = null
    webgl?.dispose()
  }
  /** How many more WebGL renderers this terminal may be given after one fails; none left is for good. */
  let webglTries = 2
  /**
   * Puts the terminal on a WebGL renderer, or leaves it on the DOM renderer
   * when that cannot be made. A lost GL context leaves a blank pane, so the
   * renderer that lost it is dropped. xterm has already waited for the context
   * to come back before saying it is lost, but a GPU reset or a wake from sleep
   * loses it once and then works, so a fresh renderer is tried once; a second
   * loss stays on the DOM renderer for good rather than blanking again.
   */
  const drawWithWebgl = (): void => {
    if (webglTries === 0 || !takeWebglPlace(webglHolder) || renderer.webgl !== null) return
    try {
      const webgl = new WebglAddon()
      webgl.onContextLoss(() => {
        webglTries--
        dropWebgl()
        if (shown()) drawWithWebgl()
        // The two renderers do not have the same cell, so the grid that fitted one may not fit the other.
        applyFit()
      })
      term.loadAddon(webgl)
      renderer.kind = 'webgl'
      renderer.webgl = webgl
    } catch {
      webglTries = 0
      dropWebgl()
    }
  }

  term.onData(hooks.onInput)
  term.onBinary((data) => {
    let out = ''
    for (let i = 0; i < data.length; i++) out += String.fromCharCode(data.charCodeAt(i) & 255)
    hooks.onInput(out)
  })

  /**
   * Fit, then tell the pty - but only when there is something to fit to and
   * only when the answer changed.
   *
   * A hidden pane measures 0x0 and FitAddon turns that into a 1x1 grid. That is
   * a real resize as far as the child process is concerned: it redraws its
   * whole UI into one column, and the damage is still there when the panel comes
   * back. Reporting an unchanged size is the milder version of the same
   * problem - every pixel of a window drag would be a SIGWINCH, and Claude
   * Code repaints on each one.
   */
  let reported: Grid | null = null
  /** The size the host says the terminal has, from one that says it in order with the output. */
  let told: Grid | null = null
  /** The size that fits the pane, as it was last measured on screen. */
  let own: Grid | null = null
  let fontSize = prefs.fontSize
  /** Set while the host may still answer the size reported last. */
  let answering: ReturnType<typeof setTimeout> | null = null
  /** Whether the pane has been off screen since it was last fitted. */
  let behind = false
  let away = false
  const awayListeners = new Set<() => void>()

  const drawLettersAt = (size: number): void => {
    if (term.options.fontSize !== size) term.options.fontSize = size
  }
  /** Whether even the smallest letters leave the terminal larger than the pane, which then scrolls over it. */
  let cut = false
  /** Whether the pane stays at the terminal's last rows, where its prompt is, until the user scrolls it up. */
  let atBottom = true
  const keepBottom = (): void => {
    if (cut && atBottom) container.scrollTop = container.scrollHeight
  }
  const setCut = (now: boolean): void => {
    if (now === cut) return
    cut = now
    atBottom = true
    container.style.overflow = now ? 'auto' : ''
    if (!now) container.scrollTop = 0
  }
  /** What fits the pane, measured without the scrollbars a cut terminal gives it. */
  const roomInPane = (): Grid | undefined => {
    if (!cut) return fit?.proposeDimensions()
    const top = container.scrollTop
    container.style.overflow = ''
    const room = fit?.proposeDimensions()
    container.style.overflow = 'auto'
    container.scrollTop = top
    return room
  }
  /** Draws the size the terminal has in the largest letters that fit it in the pane; false when none do. */
  const lettersToFit = (has: Grid, fits: Grid): boolean => {
    const largest = Math.floor(fontSize * Math.min(1, fits.cols / has.cols, fits.rows / has.rows))
    for (let size = Math.max(largest, SMALLEST_LETTERS); size >= SMALLEST_LETTERS; size--) {
      drawLettersAt(size)
      const room = roomInPane()
      if (room === undefined || (room.cols >= has.cols && room.rows >= has.rows)) return true
    }
    return false
  }
  /** Settles whose size the terminal has, and how large its letters are for it. */
  const settle = (): void => {
    if (told === null || own === null) return
    const now = answering === null && !sameGrid(told, own)
    if (shown()) {
      if (now) {
        setCut(!lettersToFit(told, own))
        keepBottom()
      } else {
        setCut(false)
        drawLettersAt(fontSize)
      }
    }
    if (now === away) return
    away = now
    for (const listener of [...awayListeners]) listener()
  }
  const awaitAnswer = (): void => {
    if (answering !== null) clearTimeout(answering)
    answering = setTimeout(() => {
      answering = null
      settle()
    }, ANSWER_MS)
  }

  const applyFit = (): void => {
    if (!fit) return
    if (!shown()) {
      behind = true
      return
    }
    // The renderer first: the cell it draws is what the fit divides by.
    drawWithWebgl()
    if (told === null) {
      fit.fit()
      own = { cols: term.cols, rows: term.rows }
    } else {
      // Measured at the letters' own size, whatever they are drawn at.
      drawLettersAt(fontSize)
      own = roomInPane() ?? own
    }
    if (own === null) return
    // Brought back on screen, the pane says its size again if the terminal has another.
    const again = behind && told !== null && !sameGrid(told, own)
    behind = false
    if (again || reported === null || !sameGrid(reported, own)) {
      reported = own
      if (told !== null && !sameGrid(told, own)) awaitAnswer()
      hooks.onResize(own.cols, own.rows)
    }
    settle()
  }

  const find = createTerminalFind(term)
  let disposed = false
  /** Whether the host has another terminal answer what the program asks. */
  let mute = false
  const answers = answerNothingWhile(term, () => mute)
  const drawnAt = ({ cols, rows, follow }: TerminalGrid): void => {
    if (follow === undefined) {
      if (shown()) return
      term.resize(cols, rows)
      // Shown again, the pane says its own size, whether or not it had said it before.
      reported = null
      return
    }
    // xterm reads what it is given later than it is given it, so the size
    // changes once it has read all that came before.
    term.write('', () => {
      if (disposed) return
      mute = !follow.answers
      // Emptied first, so that nothing about to be drawn over is laid out again.
      if (follow.fresh) term.reset()
      if (term.cols !== cols || term.rows !== rows) term.resize(cols, rows)
      // The size said here may still be on its way: the terminal said it before the host could hear.
      if (told === null && own !== null && !sameGrid(own, { cols, rows })) awaitAnswer()
      told = { cols, rows }
      if (own !== null && sameGrid(told, own) && answering !== null) {
        clearTimeout(answering)
        answering = null
      }
      settle()
    })
  }

  let drawnIn = container.ownerDocument.defaultView ?? window
  let observer: ResizeObserver | null = null
  /** Made in the window the terminal is in: one of another window hears nothing of it. */
  const watchSize = (): void => {
    if (!fit) return
    observer?.disconnect()
    observer = new drawnIn.ResizeObserver(applyFit)
    observer.observe(container)
  }
  if (fit) {
    applyFit()
    watchSize()
  } else {
    drawWithWebgl()
  }

  attachKeyBindings(term, container, hooks)
  const links = attachLinks(term, container, hooks.openLink)
  const programCopies =
    opts.programClipboard === true ? attachProgramClipboard(term, container, hooks.writeClipboard) : null

  const drawn = term.onRender(keepBottom)
  container.addEventListener('scroll', () => {
    if (cut) atBottom = container.scrollHeight - container.clientHeight - container.scrollTop < 2
  })
  // The wheel moves a cut terminal in its pane first, and goes on to the
  // terminal once the pane is at its end.
  container.addEventListener(
    'wheel',
    (e) => {
      if (!cut || e.ctrlKey || e.shiftKey) return
      const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? container.clientHeight : 1
      const end = container.scrollHeight - container.clientHeight
      const to = Math.min(end, Math.max(0, container.scrollTop + e.deltaY * unit))
      if (Math.abs(to - container.scrollTop) < 1) return
      container.scrollTop = to
      e.preventDefault()
      e.stopPropagation()
    },
    { capture: true, passive: false }
  )

  // Diagnostic only: records what a wheel event actually looked like by the
  // time it reached the pane, so a "scrolling does not work" result can name
  // whether the event arrived at all.
  let wheel: WheelRecord | null = null
  container.addEventListener(
    'wheel',
    (e) => {
      const ev = e as WheelEvent & { wheelDeltaY?: number }
      wheel = {
        deltaY: ev.deltaY,
        deltaMode: ev.deltaMode,
        wheelDeltaY: ev.wheelDeltaY,
        target: (ev.target as HTMLElement)?.className || '(none)',
        count: (wheel?.count ?? 0) + 1
      }
    },
    { capture: true, passive: true }
  )

  // Made beside the panel in focus it leaves the keyboard there: the cursor it
  // draws is the outline of a terminal without it.
  if (opts.focus !== false) term.focus()
  else drawCursorWithoutFocus(term)
  const host: TerminalHost = {
    term,
    serialize,
    fit,
    get rendererKind() {
      return renderer.kind
    },
    element: container,
    lastWheel: () => wheel,
    refit: applyFit,
    follow: () => {
      const now = container.ownerDocument.defaultView
      // None while it is still in the document of a window that has closed: whoever puts it in a place calls again.
      if (now === null || now === drawnIn) return
      // A GPU context goes with the window its canvas is in, and nothing says so: the renderer is made again.
      const wasLost = drawnIn.closed && renderer.webgl !== null
      if (wasLost) dropWebgl()
      drawnIn = now
      // Opened already, it only takes the window and document it is in now (`patches/`).
      term.open(container)
      followLinkChord(container)
      watchSize()
      if (wasLost) drawWithWebgl()
      applyFit()
    },
    drawnAt,
    elsewhere: () => away,
    onElsewhere: (listener) => {
      awayListeners.add(listener)
      return () => awayListeners.delete(listener)
    },
    find,
    takeSize: () => {
      if (own === null) return
      reported = own
      awaitAnswer()
      hooks.onTakeSize?.(own.cols, own.rows)
      settle()
    },
    setFontSize: (size) => {
      fontSize = size
      drawLettersAt(size)
    },
    repaint: () => {
      if (renderer.webgl === null) return
      renderer.webgl.clearTextureAtlas()
      term.refresh(0, term.rows - 1)
    },
    dispose: () => {
      disposed = true
      if (answering !== null) clearTimeout(answering)
      awayListeners.clear()
      answers.dispose()
      find.dispose()
      liveTerminals.delete(host)
      webglHolders.delete(webglHolder)
      observer?.disconnect()
      observer = null
      links.dispose()
      programCopies?.dispose()
      scrollbar.dispose()
      drawn.dispose()
      // Disposes the loaded addons with it, webgl's GL context included.
      term.dispose()
    }
  }
  liveTerminals.add(host)
  return host
}

/**
 * The virtual-key codes of the clipboard chords' letters, as
 * `KeyboardEvent.keyCode` carries them on every OS.
 */
const VIRTUAL_KEY = { KeyC: 0x43, KeyV: 0x56 } as const

/**
 * Whether a keydown is the key at `code`, also when it came from another
 * program.
 *
 * A key another program injects with only a virtual-key code (SendInput with
 * no scan code, as dictation tools that paste by clipboard swap do) arrives
 * with an empty `code`, because Chromium derives `code` from the scan code.
 * Its `keyCode` is still the virtual key, which is what Windows Terminal
 * matches its paste binding on. Without this the paste chord falls through to
 * xterm, which sends ^V to the program and drops the text. A key that has a
 * `code` is matched on it alone, so a layout's own letters change nothing.
 */
function isKey(e: KeyboardEvent, code: keyof typeof VIRTUAL_KEY): boolean {
  return e.code === code || (e.code === '' && e.keyCode === VIRTUAL_KEY[code])
}

/**
 * Windows Terminal's contract, which is the bar this spike is measured against:
 *
 *  - Ctrl-C copies when there is a selection and interrupts otherwise
 *  - Ctrl-Shift-C / Ctrl-Shift-V always copy and paste
 *  - Ctrl-V pastes
 *
 * The interrupt is the interaction Claude Code depends on most, so any other
 * keystroke drops a stale selection - otherwise a selection made minutes ago
 * would silently swallow the next Ctrl-C.
 */
/**
 * Opens the find bar of the terminal that has the keyboard in `view`. False when none
 * has, or the one that has it keeps no history to search (`TerminalFind.open`).
 */
export function findInFocusedTerminal(view: Window = window): boolean {
  for (const host of liveTerminals) {
    if (host.term.textarea !== undefined && host.term.textarea === view.document.activeElement) return host.find.open()
  }
  return false
}

function attachKeyBindings(term: Terminal, container: HTMLElement, hooks: TerminalHooks): void {
  const mac = isMac()
  // The selection is read before the first await: the Ctrl+C branch clears it
  // straight after calling this.
  const copy = async (): Promise<void> => {
    const text = term.getSelection()
    if (text) await copyToClipboard(container, text, hooks.writeClipboard)
  }
  // One read, one `term.paste`: main retries a refused read itself, so a
  // paste that got through late still goes in once.
  const paste = async (): Promise<void> => {
    const text = await readForPaste(container, hooks.readClipboard)
    if (text) term.paste(text)
  }

  /**
   * "the desktop has dealt with this keystroke." Both halves, and the second one is
   * the half that was missing.
   *
   * Returning `false` from a custom key event handler only stops **xterm's**
   * translation. xterm 6.0.0's `_keyDown` returns on the spot for a `false`
   * (`CoreBrowserTerminal.ts`, the `_customKeyEventHandler` test) and so never
   * reaches its own `cancel(event, true)` - so the keydown's default action
   * still stands, and Blink's built-in editing key-binding table performs the
   * native command inside the renderer, on top of whatever the branch here
   * already did. Every branch below is a keystroke the desktop answers itself, so
   * every one of them has to cancel that.
   *
   * Both halves of the clipboard bug below are that second write, measured on
   * Electron 43.3.0 / xterm 6.0.0:
   *
   *  - **Paste doubled.** One Ctrl+V with a 17-character clipboard produced a
   *    native `paste` event at xterm's own helper textarea at +0.7ms - xterm
   *    listens for `paste` on the textarea *and* on the element - and then
   *    the desktop's `clipboard:read` at +2.3ms. Two `onData` calls, 34 bytes at the
   *    pty, the text on screen twice; with bracketed paste on, two complete
   *    envelopes, so a composer receives the paste twice. 3/3, deterministic.
   *    Ctrl+Shift+V is the same event: Chromium reads it as
   *    PasteAndMatchStyle, which is still a paste at the textarea.
   *  - **Copy went stale.** `rightClickHandler` (xterm's `Clipboard.ts`) writes
   *    the current selection into that textarea and calls `select()` on it, so
   *    after any right-click over the pane there is a real DOM selection for
   *    Blink's Copy to act on. Blink issues its clipboard write at +0.2ms and
   *    it completes *after* the IPC write here resolves at +0.4ms, so Blink is
   *    deterministically the last writer and the clipboard keeps whatever was
   *    selected at the time of the right-click. 13/13, sticky, and a later
   *    left-click does not clear it.
   *
   *    Two of xterm's own listeners are why that lands where it does. It also
   *    registers a `copy` listener, which would have substituted the live
   *    selection - but it opens `if (!this.hasSelection()) return`, and the
   *    branch below has already called `term.clearSelection()` by the time the
   *    default action runs. So xterm's guard bows out and Blink copies the
   *    textarea unopposed. Clearing the selection is right and stays; what was
   *    missing is the cancel.
   *
   * **None of this is an xterm bug, and that is the sentence worth keeping.**
   * `rightClickHandler` is inert in stock xterm: its `_keyDown` translates
   * Ctrl+C itself and ends at `cancel(event, true)`, so Chromium never runs its
   * editing command and nothing ever reads that textarea. The desktop's early
   * `return false` is the only reason the native Copy runs at all. Within one
   * keystroke, whether it fires is decided by nothing but whether this handler
   * returned false - which is why Ctrl+C with **no** selection was always
   * correct, since that case falls through to xterm and is cancelled there.
   * The asymmetry is the desktop's own, so the remedy is the desktop's own.
   *
   * `pnpm fidelity` C5 and C7 are the regression. Both are counts rather than
   * substring matches, because a doubled stream contains a correct one.
   */
  const handled = (e: KeyboardEvent): false => {
    e.preventDefault()
    return false
  }

  term.attachCustomKeyEventHandler((e) => {
    if (e.type !== 'keydown') return true
    hooks.onKeyDown?.(performance.now())

    // Shift+Enter has no standard encoding, so xterm sends plain CR for it and
    // the composer submits instead of adding a line. Spike C measured which
    // sequences Claude Code's composer accepts as an inline newline - ESC CR,
    // LF, CSI 13;2u and backslash-CR all work - and ESC CR is the conventional
    // meta-Enter, so that is what the host emits.
    //
    // Its native default action is `insertLineBreak` into xterm's helper
    // textarea, and unlike the clipboard chords that has never produced a
    // second write: xterm's `_inputEvent` fires a data event only for
    // `inputType === 'insertText'`, so the resulting `input` event is dropped.
    // It is cancelled anyway, for the reason the branch exists at all - the desktop
    // emitted the sequence, so the keystroke is spent - and because "harmless"
    // there rests on Blink's editing table and on that one filter in xterm,
    // neither of which the desktop controls, while the cost of the accumulating
    // newlines is a textarea nothing here ever reads. Latent, not measured.
    if (
      e.shiftKey &&
      !e.ctrlKey &&
      !e.altKey &&
      (e.code === 'Enter' || e.code === 'NumpadEnter')
    ) {
      hooks.onInput('\x1b\r')
      return handled(e)
    }

    if (mac) {
      // A Mac terminal's contract: every Ctrl chord is the program's, Ctrl+C
      // and Ctrl+V included, and the clipboard is Cmd's. Cmd+C and Cmd+V are
      // the Edit menu's keys, answered here so the menu's own Copy and Paste
      // never run on top: a cancelled keydown is not offered to the menu. Cmd+C
      // with nothing selected is spent too, for the stale-textarea reason
      // below.
      const cmd = e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey
      if (cmd && isKey(e, 'KeyC')) {
        if (term.hasSelection()) {
          void copy()
          term.clearSelection()
        }
        return handled(e)
      }
      if (cmd && isKey(e, 'KeyV')) {
        void paste()
        return handled(e)
      }
    }

    const mod = !mac && e.ctrlKey && !e.altKey
    // Ctrl+Shift+C and Ctrl+Shift+V: Chromium binds an editing command to the
    // second of these (PasteAndMatchStyle) and, as measured, nothing to the
    // first. They are cancelled alike regardless, because which chords Blink
    // has a command for is not a fact about the desktop and is not one to encode here.
    if (mod && e.shiftKey && isKey(e, 'KeyC')) {
      void copy()
      return handled(e)
    }
    if (mod && e.shiftKey && isKey(e, 'KeyV')) {
      void paste()
      return handled(e)
    }
    if (mod && !e.shiftKey && isKey(e, 'KeyC') && term.hasSelection()) {
      void copy()
      term.clearSelection()
      return handled(e)
    }
    if (mod && !e.shiftKey && isKey(e, 'KeyV')) {
      void paste()
      return handled(e)
    }

    const isModifierOnly = ['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)
    if (!isModifierOnly && term.hasSelection()) term.clearSelection()
    return true
  })
}
