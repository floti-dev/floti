import { type TerminalKey, TerminalKind, terminalArrows, terminalHeld } from '../../modules/mobile-core/src'
import type { TerminalId } from '../runtime/types'

/** What the core knows a terminal by. */
export const keyOf = (host: string, { kind, id }: TerminalId): TerminalKey => ({
  host,
  kind: kind === 'session' ? TerminalKind.Session : TerminalKind.Plain,
  id: BigInt(id)
})

/** What the core says of a terminal it keeps. */
export function coreTerminal(host: string, id: TerminalId) {
  const key = keyOf(host, id)
  return { isHeld: () => terminalHeld(key), wantsArrows: () => terminalArrows(key) }
}
