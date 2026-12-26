import { parseColor } from '../../../../core/src/theme/color'
import { terminalLook } from '../../../../core/src/theme/themes'
import type { Theme } from '../../theme'

/** What of a terminal is not its program's: what it stands on, and the text, cursor and selection nobody coloured. */
export interface TerminalColors {
  readonly ground: string
  readonly text: string
  readonly cursor: string
  readonly selection: string
}

/** Its own look, where a theme's ground would hide what programs draw (DESIGN.md, "Foreign-ground islands"). */
const ITS_OWN: TerminalColors = { ground: '#11121a', text: '#c9d1d9', cursor: '#f0c674', selection: '#2b4a6f' }

export function terminalColors({ roles, kind }: Pick<Theme, 'roles' | 'kind'>): TerminalColors {
  const look = terminalLook(roles, kind)
  return look ? { ground: look.ground, text: look.fg, cursor: look.cursor, selection: look.selection } : ITS_OWN
}

/** A colour as Android has it: alpha, red, green and blue in the bytes of an int. */
export function argbOf(color: string): number {
  const parsed = parseColor(color)
  if (!parsed) throw new Error(`Not a colour: ${color}`)
  const { r, g, b, a } = parsed
  return (Math.round(a * 255) << 24) | (Math.round(r) << 16) | (Math.round(g) << 8) | Math.round(b)
}
