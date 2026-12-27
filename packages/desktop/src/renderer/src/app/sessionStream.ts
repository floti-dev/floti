import { LOCAL_HOST_KEY } from '@floti/core/types'
import type { TerminalGrid } from '../../../shared/host/streams'
import { eachHostBridge, eachTerminalGrid } from './bridge'

/**
 * Output routing for hosted sessions, with a buffer in front of it.
 *
 * The order of events at launch is: the renderer asks main to start a session,
 * main spawns the pty and its first bytes arrive immediately, and only then
 * does the `session:start` promise resolve, React render the panel, and the
 * terminal exist to write to. Everything Claude Code printed in that window -
 * which on a cold start is its banner and often a trust prompt - would go
 * nowhere.
 *
 * So the subscription is installed at import time, before any launch can be
 * issued, and output for a session with no pane yet is held until one attaches.
 * The alternative, buffering in the main process, needs a second channel for
 * "the pane is ready now" and puts renderer lifecycle in main's model.
 *
 * The size a session's terminal has on its host comes the same way, ahead of
 * what was written for it, and keeps its place in what is held.
 *
 * A session is its host and its row id there: each host numbers its own, so
 * output is heard on each host's own bridge, from the moment that bridge is
 * made, and kept apart by host. This PC's host is `LOCAL_HOST_KEY`.
 */

export interface SessionSink {
  write: (data: string) => void
  /** What is written next was made for a terminal of this size. */
  grid: (grid: TerminalGrid) => void
}

const sinks = new Map<string, SessionSink>()
const pending = new Map<string, Array<(sink: SessionSink) => void>>()

/** One session's key across every host. */
const keyOf = (host: string, id: number): string => `${host}\n${String(id)}`

/** Hands `give` a session's sink now, or once it has one. */
function pass(key: string, give: (sink: SessionSink) => void): void {
  const sink = sinks.get(key)
  if (sink) {
    give(sink)
    return
  }
  const buffered = pending.get(key)
  if (buffered) buffered.push(give)
  else pending.set(key, [give])
}

eachHostBridge((host, bridge) => {
  bridge.on('session:data', ({ id, data }) => pass(keyOf(host, id), (sink) => sink.write(data)))
})
eachTerminalGrid('session:data', (host, id, grid) => pass(keyOf(host, id), (sink) => sink.grid(grid)))

/**
 * Routes a session's output to `sink`, replaying anything that arrived first.
 * Returns the detach function; detaching does not resume buffering, because a
 * pane that has gone away is not coming back.
 */
export function attachSessionSink(id: number, sink: SessionSink, host: string = LOCAL_HOST_KEY): () => void {
  const key = keyOf(host, id)
  sinks.set(key, sink)

  const buffered = pending.get(key)
  if (buffered) {
    pending.delete(key)
    for (const give of buffered) give(sink)
  }

  return () => {
    if (sinks.get(key) === sink) sinks.delete(key)
  }
}

/** Drops anything held for a session that will never get a pane. */
export function forgetSession(id: number, host: string = LOCAL_HOST_KEY): void {
  const key = keyOf(host, id)
  sinks.delete(key)
  pending.delete(key)
}
