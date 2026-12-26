import type { HostRuntime, Stream, StreamListener, TerminalId, TerminalListener, TerminalStream } from '../../runtime/types'
import type { Grid } from './size'

/** Gives the terminal the phone's size, which stands until it is given back or someone types elsewhere. */
export const takeSize = (host: Pick<HostRuntime, 'request'>, { kind, id }: TerminalId, grid: Grid): Promise<unknown> =>
  kind === 'session'
    ? host.request('session:takeSize', { hostSessionId: id, ...grid })
    : host.request('pterm:takeSize', { id, ...grid })

export const giveSize = (host: Pick<HostRuntime, 'request'>, { kind, id }: TerminalId): Promise<unknown> =>
  kind === 'session' ? host.request('session:giveSize', { hostSessionId: id }) : host.request('pterm:giveSize', { id })

/** Has the core follow the terminal, not to watch only. */
export const follow = (
  host: Pick<HostRuntime, 'openTerminal'>,
  terminal: TerminalId,
  listener: TerminalListener
): TerminalStream =>
  host.openTerminal(terminal, terminal.kind === 'session' ? 'session:data' : 'pterm:data', { id: terminal.id }, listener)

/** Follows the terminal in JavaScript, with keys or only to watch. */
export const listen = (
  host: Pick<HostRuntime, 'openStream'>,
  { kind, id }: TerminalId,
  watch: boolean,
  listener: StreamListener
): Stream =>
  host.openStream(kind === 'session' ? 'session:data' : 'pterm:data', watch ? { id, watch } : { id }, listener)
