// A full-screen program such as Claude Code draws in its full-screen mode: on
// the alternate screen, with the mouse taken (1000, 1002, 1006), a history of
// its own that the wheel scrolls by rows, and an input box that stays at the
// foot. A terminal that shows it has no history to scroll: only wheel reports
// move it. The fake agents' `/full-screen` opens it.
//
// It scrolls as Claude Code 2.1.358 was recorded to: steps that come at once go
// one row each and two more, further when they follow others closely, in two
// screens, and what lies over the text's first and last row comes in a third.

const FOOT = 4
/** Steps closer to the last than this go further, in ms, and by so many rows. */
const CLOSE = 80
const FURTHER = 5
/** Between the screens of one scroll, in ms. */
const BETWEEN = 15

/**
 * Draws it with `count` lines of history, which one step of the wheel moves by
 * `step` rows and each more that comes with it by one. Answers what takes the
 * keys: Enter adds the typed line to the history, and Ctrl+C leaves the screen as
 * it was and calls `onLeave`.
 */
export function openFullScreen({ step, count, onLeave }) {
  const history = Array.from({ length: count }, (_, n) => (n % 7 === 6 ? '' : `line ${n + 1} of the conversation`))
  let typed = ''
  // Rows up from the end.
  let back = 0
  // Whether the header and the button are over the text by now.
  let laid = true
  let lastWheel = 0
  /** @type {(() => void)[]} */
  let coming = []
  let timer = null
  // Where it scrolls to.
  let target = 0

  const roomOf = () => Math.max(1, (process.stdout.rows ?? 24) - 1 - FOOT)
  const most = () => Math.max(0, history.length - roomOf())

  const draw = () => {
    const room = roomOf()
    back = Math.min(Math.max(back, 0), most())
    const from = Math.max(0, history.length - back - room)
    const shown = history.slice(from, from + room)
    const rule = '─'.repeat(process.stdout.columns ?? 80)
    const lines = [
      '\x1b[7mFull screen\x1b[0m',
      ...Array.from({ length: room }, (_, row) => over(row, room, from) ?? shown[row] ?? ''),
      rule,
      `> ${typed}`,
      rule,
      back > 0 ? `${back} rows back` : 'at the end'
    ]
    const text = lines.map((line, row) => `\x1b[${row + 1};1H${line}\x1b[K`).join('')
    process.stdout.write(`\x1b[?2026h${text}\x1b[${room + 3};${3 + typed.length}H\x1b[?2026l`)
  }

  /** What lies over the text in `row` of it. */
  const over = (row, room, from) => {
    if (!laid || back === 0) return null
    if (row === 0 && from > 0) return `\x1b[48;5;237m> asked before line ${from + 1}\x1b[m`
    return row === room - 1 ? `${history[from + row] ?? ''}\x1b[15G\x1b[48;5;238m Jump to bottom \x1b[m` : null
  }

  const next = () => {
    coming.shift()?.()
    draw()
    timer = coming.length > 0 ? setTimeout(next, BETWEEN) : null
  }

  /** `steps` came at once, more than 0 for what is older. */
  const wheel = (steps) => {
    const now = Date.now()
    const further = now - lastWheel < CLOSE ? FURTHER : 0
    lastWheel = now
    const from = target
    target = Math.min(Math.max(from + Math.sign(steps) * (Math.abs(steps) + step - 1 + further), 0), most())
    if (target === from) return
    const [first, to] = [from + Math.trunc(((target - from) * 3) / 4), target]
    // Those of the last scroll still come, but for what lies over its text.
    coming = coming.filter((screen) => !screen.lays)
    const lay = Object.assign(() => (laid = true), { lays: true })
    coming.push(
      () => ([back, laid] = [first, false]),
      () => (back = to),
      lay
    )
    timer ??= setTimeout(next, 0)
  }

  /** Shows the end at once, whatever was still to come. */
  const toEnd = () => {
    clearTimeout(timer)
    ;[timer, coming, back, target, laid] = [null, [], 0, 0, true]
  }

  const leave = () => {
    clearTimeout(timer)
    process.stdout.off('resize', draw)
    process.stdout.write('\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?1049l')
    onLeave()
  }

  process.stdout.write('\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h')
  process.stdout.on('resize', draw)
  draw()
  return (chunk) => {
    let steps = 0
    let typedSome = false
    // eslint-disable-next-line no-control-regex
    for (const [key, button] of chunk.matchAll(/\x1b\[<(\d+);\d+;\d+[Mm]|\x1b\[[\d;?]*[A-Za-z]|[\s\S]/g)) {
      if (key === '\x03') return leave()
      if (button !== undefined) {
        steps += button === '64' ? 1 : button === '65' ? -1 : 0
        continue
      }
      typedSome = true
      if (key === '\r') {
        history.push(typed)
        typed = ''
        toEnd()
      } else if (key === '\x7f') typed = typed.slice(0, -1)
      else if (key >= ' ') typed += key
    }
    if (steps !== 0) wheel(steps)
    if (typedSome) draw()
  }
}
