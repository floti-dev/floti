// The terminal's page: one read-only xterm, drawn at the session's own size.
// It opens with its text at its real size, to drag, and a double tap or a pinch
// shows the whole width. `place.js` is in here too. It runs in a WebView with no
// network. The app gives it bytes to draw and it answers when they are drawn
// (`../messages.ts`).
/* global EDGE, wholeScale, openScale, gridFor, within, endTop, Terminal, Unicode11Addon, document, window, requestAnimationFrame, cancelAnimationFrame, FontFace, ResizeObserver */
;(() => {
  'use strict'
  // The desktop's terminal (`packages/desktop/src/renderer/src/terminal.ts`).
  // Its palette is fixed in every theme (DESIGN.md, "Foreign-ground islands"),
  // and the rest comes from the app with its start.
  const THEME = {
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
  /** The size text has at a scale of 1. */
  const FONT_SIZE = 12.5

  const view = document.getElementById('view')
  const sheet = document.getElementById('sheet')
  const touch = document.getElementById('touch')
  const tell = (message) => window.ReactNativeWebView.postMessage(JSON.stringify(message))

  let term = null
  let motion = true
  /** Where the sheet is: its scale, and its left and top in the view. */
  let scale = 1
  let x = 0
  let y = 0
  /** Whether it shows its whole width. */
  let whole = false
  /** Whether it stays at the end of what is written as more comes. */
  let follows = true

  // ---- The terminal ----

  async function start(font) {
    const face = new FontFace('Cascadia Mono', bytesOf(font))
    document.fonts.add(await face.load())
  }

  /** The size of a character, which no session's size changes. */
  let cell = null
  function measure() {
    begin(10, 2)
    const { width, height } = size()
    cell = { width: width / 10, height: height / 2 }
    term.dispose()
    term = null
    sheet.replaceChildren()
    tellRoom()
  }

  let told = ''
  function tellRoom() {
    if (!cell || view.clientHeight === 0) return
    const { cols, rows } = gridFor(room(), cell)
    if (cols < 1 || rows < 1 || told === `${cols} ${rows}`) return
    told = `${cols} ${rows}`
    tell({ type: 'room', cols, rows })
  }

  /** How the program wants its arrow keys. */
  let application = false
  function tellArrows() {
    const now = term !== null && term.modes.applicationCursorKeysMode
    if (now === application) return
    application = now
    tell({ type: 'arrows', application })
  }

  function begin(cols, rows) {
    const again = term?.cols === cols
    term?.dispose()
    sheet.replaceChildren()
    term = new Terminal({
      cols,
      rows,
      allowProposedApi: true,
      fontFamily: '"Cascadia Mono", monospace',
      fontSize: FONT_SIZE,
      lineHeight: 1,
      letterSpacing: 0,
      scrollback: 10000,
      minimumContrastRatio: 1,
      drawBoldTextInBrightColors: false,
      rescaleOverlappingGlyphs: true,
      cursorBlink: false,
      cursorStyle: 'block',
      cursorInactiveStyle: 'outline',
      disableStdin: true,
      theme: THEME
    })
    term.loadAddon(new Unicode11Addon.Unicode11Addon())
    term.unicode.activeVersion = '11'
    term.open(sheet)
    // Nothing here is typed into, and nothing may bring up the keyboard.
    if (term.textarea) term.textarea.disabled = true
    showCursor(term)
    // Begun again, as after a reconnect, it stays as the user has it.
    if (again) place()
    else open()
  }

  /** xterm draws no cursor before its first focus, which this one never has. */
  function showCursor(shown) {
    const service = shown._core?.coreService
    if (typeof service?.isCursorInitialized === 'boolean') service.isCursorInitialized = true
  }

  function bytesOf(base64) {
    const text = atob(base64)
    const bytes = new Uint8Array(text.length)
    for (let at = 0; at < text.length; at++) bytes[at] = text.charCodeAt(at)
    return bytes
  }

  // ---- Where it is ----

  const size = () => {
    const screen = sheet.querySelector('.xterm-screen')
    return { width: screen?.offsetWidth || 1, height: screen?.offsetHeight || 1 }
  }
  const room = () => ({ width: view.clientWidth, height: view.clientHeight })
  const fitting = () => wholeScale(room(), size())
  const most = () => Math.max(1.5, fitting() * 2)

  function place() {
    const at = within(room(), size(), scale, x, y)
    x = at.x
    y = at.y
    sheet.style.transform = `translate(${x}px, ${y}px) scale(${scale})`
    whole = scale <= fitting() * 1.01
  }

  /** How high what is written on the screen is, down to its last line or the cursor. */
  function written() {
    const buffer = term.buffer.active
    let rows = term.rows
    while (rows - 1 > buffer.cursorY && !buffer.getLine(buffer.baseY + rows - 1)?.translateToString(true)) rows--
    return (size().height / term.rows) * rows
  }
  const end = () => endTop(room(), written(), scale)

  function toEnd() {
    follows = true
    y = end()
    place()
  }

  /** At a size to read, from the left, where the agent asks. */
  function open() {
    scale = openScale(room(), size())
    x = EDGE
    toEnd()
  }

  function showWhole() {
    scale = fitting()
    toEnd()
  }

  /** After the user moved it: it follows again from the end. */
  function look() {
    const buffer = term.buffer.active
    follows = buffer.viewportY === buffer.baseY && Math.abs(y - end()) < 8
  }

  let following = 0
  function drawn() {
    if (!follows || following !== 0) return
    following = requestAnimationFrame(() => {
      following = 0
      if (term && follows) toEnd()
    })
  }

  function zoomTo(next, at) {
    const to = Math.min(most(), Math.max(fitting(), next))
    x = at.x - ((at.x - x) * to) / scale
    y = at.y - ((at.y - y) * to) / scale
    scale = to
    place()
    look()
  }

  /** Part of a line that a drag has moved and the scrollback has not. */
  let rest = 0

  /** Moves by a drag: over the screen first, then through what scrolled off it. */
  function pan(dx, dy) {
    x += dx
    const buffer = term.buffer.active
    const back = dy < 0 && buffer.viewportY < buffer.baseY
    const from = y
    if (!back) y += dy
    place()
    const left = back ? dy : dy - (y - from)
    if (left !== 0) scroll(left)
    look()
  }

  function scroll(left) {
    rest += left / ((size().height / term.rows) * scale)
    const lines = Math.trunc(rest)
    rest -= lines
    if (lines !== 0) term.scrollLines(-lines)
  }

  // ---- Fingers ----

  const fingers = new Map()
  let pinch = null
  let moved = false
  let speed = { x: 0, y: 0, at: 0 }
  let gliding = 0
  let tapped = null

  const middle = () => {
    const [a, b] = [...fingers.values()]
    return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, apart: Math.max(1, Math.hypot(a.x - b.x, a.y - b.y)) }
  }

  touch.addEventListener('pointerdown', (event) => {
    event.preventDefault()
    cancelAnimationFrame(gliding)
    touch.setPointerCapture(event.pointerId)
    if (fingers.size === 0) {
      moved = false
      rest = 0
      speed = { x: 0, y: 0, at: event.timeStamp }
    }
    fingers.set(event.pointerId, { x: event.clientX, y: event.clientY, fromX: event.clientX, fromY: event.clientY })
    pinch = fingers.size === 2 ? middle() : null
  })

  touch.addEventListener('pointermove', (event) => {
    const finger = fingers.get(event.pointerId)
    if (!finger || !term) return
    const dx = event.clientX - finger.x
    const dy = event.clientY - finger.y
    if (!moved && Math.hypot(event.clientX - finger.fromX, event.clientY - finger.fromY) < 8) return
    moved = true
    finger.x = event.clientX
    finger.y = event.clientY
    if (fingers.size === 2 && pinch) {
      const now = middle()
      x += now.x - pinch.x
      y += now.y - pinch.y
      zoomTo((scale * now.apart) / pinch.apart, now)
      pinch = now
    } else if (fingers.size === 1) {
      const ms = Math.max(1, event.timeStamp - speed.at)
      speed = { x: dx / ms, y: dy / ms, at: event.timeStamp }
      pan(dx, dy)
    }
  })

  const lift = (event) => {
    if (!fingers.delete(event.pointerId)) return
    pinch = null
    if (fingers.size > 0 || !term) return
    if (moved) {
      if (event.type === 'pointerup' && event.timeStamp - speed.at < 60) glide()
      return
    }
    const at = { x: event.clientX, y: event.clientY, when: event.timeStamp }
    if (tapped && at.when - tapped.when < 320 && Math.hypot(at.x - tapped.x, at.y - tapped.y) < 30) {
      tapped = null
      if (whole) magnify(at)
      else showWhole()
    } else tapped = at
  }
  touch.addEventListener('pointerup', lift)
  touch.addEventListener('pointercancel', lift)

  /** From the whole width to a size to read, where it was tapped. */
  function magnify(at) {
    const atEnd = follows
    const readable = openScale(room(), size())
    zoomTo(readable > scale * 1.01 ? readable : scale * 1.6, at)
    if (atEnd) toEnd()
  }

  function glide() {
    if (!motion) return
    let last = null
    const step = (now) => {
      const ms = last === null ? 16 : Math.min(48, now - last)
      last = now
      pan(speed.x * ms, speed.y * ms)
      const slower = 0.94 ** (ms / 16)
      speed.x *= slower
      speed.y *= slower
      if (Math.hypot(speed.x, speed.y) > 0.02) gliding = requestAnimationFrame(step)
    }
    if (Math.hypot(speed.x, speed.y) > 0.15) gliding = requestAnimationFrame(step)
  }

  // ---- The app ----

  let queue = Promise.resolve()

  function wear(colors) {
    Object.assign(THEME, {
      background: colors.ground,
      foreground: colors.text,
      cursor: colors.cursor,
      cursorAccent: colors.ground,
      selectionBackground: colors.selection
    })
    if (term) term.options.theme = { ...THEME }
  }

  function take(message) {
    switch (message.type) {
      case 'start':
        motion = message.motion
        wear(message.colors)
        return start(message.font)
          .catch(() => {})
          .then(measure)
      case 'begin':
        return begin(message.cols, message.rows)
      case 'data': {
        const done = () => tell({ type: 'drawn', id: message.id })
        if (!term) done()
        else {
          term.write(bytesOf(message.bytes), () => {
            done()
            drawn()
            tellArrows()
          })
        }
        return undefined
      }
      case 'motion':
        motion = message.on
        return undefined
      case 'colors':
        wear(message.colors)
    }
    return undefined
  }

  // Android tells the document and iOS the window.
  const heard = (event) => {
    if (typeof event.data !== 'string') return
    const message = JSON.parse(event.data)
    queue = queue.then(() => take(message))
  }
  document.addEventListener('message', heard)
  window.addEventListener('message', heard)

  new ResizeObserver(() => {
    tellRoom()
    if (!term) return
    if (whole) scale = fitting()
    if (follows) toEnd()
    else place()
  }).observe(view)

  tell({ type: 'loaded' })
})()
