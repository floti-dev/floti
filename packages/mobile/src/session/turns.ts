import type { HostRuntime } from '../runtime/types'

export interface Grid {
  readonly cols: number
  readonly rows: number
}

/** What a client asks of a session beside its text, since protocol 4.17. */
interface Asks {
  'session:takeSize': [{ hostSessionId: number } & Grid, unknown]
  'session:giveSize': [{ hostSessionId: number }, unknown]
  'session:interrupt': [{ hostSessionId: number }, { interrupted: boolean }]
}

type Asking = Pick<HostRuntime, 'request'>

function ask<C extends keyof Asks>(host: Asking, channel: C, payload: Asks[C][0]): Promise<Asks[C][1]> {
  return (host.request as (channel: string, payload: unknown) => Promise<unknown>)(channel, payload)
}

/** Lays the session out for this phone, until it is given back, the phone leaves or someone types elsewhere. */
export const takeSize = (host: Asking, session: number, { cols, rows }: Grid) =>
  ask(host, 'session:takeSize', { hostSessionId: session, cols, rows })

export const giveSize = (host: Asking, session: number) => ask(host, 'session:giveSize', { hostSessionId: session })

/** Stops the turn the session is in, with its program's own key. The host does nothing when there is none. */
export const interrupt = (host: Asking, session: number) => ask(host, 'session:interrupt', { hostSessionId: session })
