import { awayOf } from '../hosts/home'
import { explain } from '../hosts/problems'
import { type Host, type HostState, RequestFailed } from '../runtime/types'

/** Why nothing can be started or ended on a host now, or null when it can. */
export function whyAway(state: HostState, host: Host): string | null {
  if (state.state === 'online') return null
  const away = awayOf(state)
  if (away) return `${explain(away, host).title}.`
  return state.state === 'connecting' && state.after === null
    ? `Connecting to ${host.name}…`
    : `Reconnecting to ${host.name}…`
}

/** Why a start came to nothing. One whose answer was lost may have started all the same. */
export function whyNotStarted(error: unknown, host: Host, what: 'session' | 'terminal' = 'session'): string {
  const why = whyFailed(error, host)
  return error instanceof RequestFailed && error.kind === 'offline' ? `${why} The ${what} may have started.` : why
}

/** Why a request came to nothing: in the host's words when it refused. */
export function whyFailed(error: unknown, host: Host): string {
  if (error instanceof RequestFailed && error.kind === 'offline') return `Lost the connection to ${host.name}.`
  return error instanceof Error ? error.message : String(error)
}
