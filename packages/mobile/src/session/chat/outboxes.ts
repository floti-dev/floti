import type { ChatHost } from '../../../../core/src/chat/host'
import { Outbox } from '../../../../core/src/chat/outbox'
import { samePlace } from '../../runtime/place'
import type { HostRuntime } from '../../runtime/types'

const outboxes = new WeakMap<HostRuntime, Map<number, Outbox>>()

/** The one outbox of a session, which keeps what was typed for as long as the app runs. */
export function outboxOf(host: HostRuntime, session: number): Outbox {
  let ofHost = outboxes.get(host)
  if (!ofHost) outboxes.set(host, (ofHost = new Map()))
  let outbox = ofHost.get(session)
  if (!outbox) ofHost.set(session, (outbox = new Outbox(chatHostOf(host), session)))
  return outbox
}

const chatHostOf = (host: HostRuntime): ChatHost => ({
  state: host.state,
  sessions: host.sessions,
  request: (channel, payload) => host.request(channel, payload),
  subscribe: (channel, key, listener) => host.subscribe(channel, key, listener),
  here: () => {
    const then = host.host.get()
    return () => samePlace(then, host.host.get())
  }
})
