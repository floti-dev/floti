import type { RouteState } from '../../../../crates/floti-protocol/generated/floti-protocol.generated'
import { type HostRuntime, RequestFailed } from '../runtime/types'

/** What the switch for reaching a computer from anywhere shows. */
export interface Anywhere {
  readonly on: boolean
  /** The line under it: what stands in its way, or what it waits for. */
  readonly line: string | null
  /** It is on and does not work. */
  readonly trouble: boolean
}

export function anywhereOf({ address, joined, problem }: RouteState): Anywhere {
  if (problem !== null) return { on: true, line: problem, trouble: true }
  if (address === null) return { on: false, line: null, trouble: false }
  return { on: true, line: joined ? null : 'Connecting to a relay…', trouble: false }
}

/** Has the computer reached from anywhere no more. That may cut the connection before the answer comes, which is no failure. */
export async function turnOff(host: Pick<HostRuntime, 'request'>): Promise<void> {
  try {
    await host.request('settings:write', { reachAnywhere: false })
  } catch (error) {
    if (!(error instanceof RequestFailed && error.kind === 'offline')) throw error
  }
}
