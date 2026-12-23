import type { RouteState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'

/** What the switch for reaching a computer from anywhere shows. */
export interface Anywhere {
  readonly on: boolean
  /** The line under it. */
  readonly line: string
  /** It is on and does not work. */
  readonly trouble: boolean
}

/** `relayed` is whether this phone is connected through the relay now. */
export function anywhereOf({ address, joined, problem }: RouteState, relayed: boolean): Anywhere {
  if (problem !== null) return { on: true, line: problem, trouble: true }
  if (address === null) return { on: false, line: 'A relay passes the traffic on and cannot read it.', trouble: false }
  if (relayed) {
    return { on: true, line: 'This phone is connected through the relay. Turning this off disconnects it.', trouble: false }
  }
  if (!joined) return { on: true, line: 'The computer is connecting to a relay…', trouble: false }
  return { on: true, line: 'A relay passes the traffic on and cannot read it.', trouble: false }
}
