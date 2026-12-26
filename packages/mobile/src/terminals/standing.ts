import type { Welcome } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import type { HostState, HostTerminal, HostTerminals } from '../runtime/types'

/** Which terminal a page is of. Its start is not known yet of one that was just opened, on the connection `openedOn`. */
export interface Which {
  readonly id: number
  readonly startedAtMs: number | null | undefined
  readonly openedOn: Welcome | null
}

/**
 * How a page's terminal is now. `opening`: its host opened it and has not
 * listed it yet. `away`: its host is, or has not listed its terminals since,
 * and the number may be another terminal's by then.
 */
export type Standing = 'open' | 'opening' | 'closed' | 'away'

export function standingOf(state: HostState, terminals: HostTerminals, which: Which): Standing {
  if (state.state !== 'online' || !terminals.current) return 'away'
  const terminal = listedAs(terminals, which)
  if (terminal) return terminal.exited ? 'closed' : 'open'
  return which.startedAtMs === undefined && which.openedOn === state.welcome ? 'opening' : 'closed'
}

/** The terminal a page is of, as it was last listed. */
export function listedAs({ list }: HostTerminals, { id, startedAtMs }: Omit<Which, 'openedOn'>): HostTerminal | null {
  const found = list.find((each) =>
    each.id === id && (startedAtMs === undefined ? !each.exited : each.startedAtMs === startedAtMs)
  )
  return found ?? null
}
