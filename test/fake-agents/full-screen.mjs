// A full-screen program such as Claude Code draws in its full-screen mode: on
// the alternate screen, with the mouse taken (1000, 1002, 1006), a history of
// its own that a step of the wheel scrolls by rows, and an input box that stays
// at the foot. A terminal that shows it has no history to scroll: only wheel
// reports move it. The fake agents' `/full-screen` opens it.

const FOOT = 4

/**
 * Draws it with `count` lines of history, which a step of the wheel moves by
 * `step` rows. Answers what takes the keys: Enter adds the typed line to the
 * history, and Ctrl+C leaves the screen as it was and calls `onLeave`.
 */
export function openFullScreen({ step, count, onLeave }) {
  const history = Array.from({ length: count }, (_, n) => (n % 7 === 6 ? '' : `line ${n + 1} of the conversation`))
  let typed = ''
  // Rows up from the end.
  let back = 0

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
      ...Array.from({ length: room }, (_, row) => shown[row] ?? ''),
      rule,
      `> ${typed}`,
      rule,
      back > 0 ? `${back} rows back` : 'at the end'
    ]
    const text = lines.map((line, row) => `\x1b[${row + 1};1H${line}\x1b[K`).join('')
    process.stdout.write(`\x1b[?2026h${text}\x1b[${room + 3};${3 + typed.length}H\x1b[?2026l`)
  }

  const leave = () => {
    process.stdout.off('resize', draw)
    process.stdout.write('\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?1049l')
    onLeave()
  }

  process.stdout.write('\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h')
  process.stdout.on('resize', draw)
  draw()
  return (chunk) => {
    // eslint-disable-next-line no-control-regex
    for (const [key, button] of chunk.matchAll(/\x1b\[<(\d+);\d+;\d+[Mm]|\x1b\[[\d;?]*[A-Za-z]|[\s\S]/g)) {
      if (key === '\x03') return leave()
      if (button === '64') back = Math.min(back + step, most())
      else if (button === '65') back = Math.max(back - step, 0)
      else if (key === '\r') {
        history.push(typed)
        ;[typed, back] = ['', 0]
      } else if (key === '\x7f') typed = typed.slice(0, -1)
      else if (key >= ' ') typed += key
    }
    draw()
  }
}
