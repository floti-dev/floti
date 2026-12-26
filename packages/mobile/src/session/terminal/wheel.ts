import { type Modes as KeyModes, typedBy } from './strokes'

/**
 * How a full-screen program takes the wheel: not at all, as arrow keys, or as
 * mouse reports, whose places are bytes, UTF-8 characters or numbers.
 */
export type WheelMode = 'ignored' | 'arrows' | 'bytes' | 'utf8' | 'sgr'

/** Steps of the wheel over a cell, which is counted from 1. More than 0 goes to what is older. */
export interface Wheel {
  readonly steps: number
  readonly col: number
  readonly row: number
}

/** What a program asked of its keys and of the wheel. */
export interface Modes extends KeyModes {
  readonly wheel: WheelMode
}

/** The last place a byte tells, and a character of two bytes. */
const MOST = { bytes: 223, utf8: 2015 } as const

/** What the wheel sends the program, as xterm does. */
export function wheeledBy({ steps, col, row }: Wheel, modes: Modes): Uint8Array {
  const [times, older] = [Math.abs(steps), steps > 0]
  if (modes.wheel === 'ignored') return new Uint8Array()
  if (modes.wheel === 'arrows') return encode(typedBy({ key: older ? 'up' : 'down', times }, modes))
  const button = older ? 64 : 65
  if (modes.wheel === 'sgr') return encode(`\x1b[<${button};${col};${row}M`.repeat(times))
  const most = MOST[modes.wheel]
  const [x, y] = [Math.min(col, most) + 32, Math.min(row, most) + 32]
  const report = `\x1b[M${String.fromCharCode(button + 32, x, y)}`.repeat(times)
  return modes.wheel === 'utf8' ? encode(report) : Uint8Array.from(report, (each) => each.charCodeAt(0))
}

const encoder = new TextEncoder()
const encode = (text: string) => encoder.encode(text)
