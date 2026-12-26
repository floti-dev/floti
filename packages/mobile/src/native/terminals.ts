import { type TerminalKey, TerminalKind, TerminalWheel, terminalHeld, terminalModes } from '../../modules/mobile-core/src'
import type { TerminalId } from '../runtime/types'
import type { WheelMode } from '../session/terminal/wheel'

/** What the core knows a terminal by. */
export const keyOf = (host: string, { kind, id }: TerminalId): TerminalKey => ({
  host,
  kind: kind === 'session' ? TerminalKind.Session : TerminalKind.Plain,
  id: BigInt(id)
})

const WHEELS: Record<TerminalWheel, WheelMode> = {
  [TerminalWheel.Ignored]: 'ignored',
  [TerminalWheel.Arrows]: 'arrows',
  [TerminalWheel.Bytes]: 'bytes',
  [TerminalWheel.Utf8]: 'utf8',
  [TerminalWheel.Sgr]: 'sgr'
}

/** What the core says of a terminal it keeps. */
export function coreTerminal(host: string, id: TerminalId) {
  const key = keyOf(host, id)
  return {
    isHeld: () => terminalHeld(key),
    modes: () => {
      const modes = terminalModes(key)
      return { ...modes, wheel: WHEELS[modes.wheel] }
    }
  }
}
