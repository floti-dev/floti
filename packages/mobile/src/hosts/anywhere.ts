import type { RouteState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** What the switch for reaching a computer from anywhere shows. */
export interface Anywhere {
  readonly on: boolean
  /** The line under it. */
  readonly line: string
  /** It is on and does not work. */
  readonly trouble: boolean
}

export function anywhereOf({ address, joined, problem }: RouteState): Anywhere {
  if (problem !== null) return { on: true, line: problem, trouble: true }
  if (address === null) return { on: false, line: 'A relay passes the traffic on and cannot read it.', trouble: false }
  if (!joined) return { on: true, line: 'The computer is connecting to a relay…', trouble: false }
  return {
    on: true,
    line: 'A relay passes the traffic on and cannot read it. Turning this off disconnects a phone that came this way.',
    trouble: false
  }
}
