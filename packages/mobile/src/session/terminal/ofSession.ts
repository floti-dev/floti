import { coreTerminal } from '../../native/terminals'
import type { HostRuntime } from '../../runtime/types'
import { clock } from '../clock'
import { type LiveTerminal, terminalOf } from './live'

/** The one terminal of a session, for its page and for its menu. */
export const terminalOfSession = (host: HostRuntime, sessionId: number): LiveTerminal =>
  terminalOf(host, sessionId, clock, coreTerminal(host.id, { kind: 'session', id: sessionId }))
