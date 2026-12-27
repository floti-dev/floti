import type { HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * The groups a host keeps and the panels of each, which every device of the
 * person's shows alike. A host of an earlier minor version does not serve the
 * channels, and neither does one that is not connected; both read null.
 */
export function createPanelsAdapter(link: HostReach, log: (line: string) => void = () => undefined): HostAdapter {
  const act = forAction(link)
  const groups = kept<P.KeptGroups>()
  const panels = kept<P.KeptPanels>()

  link.onConnected((connection) => {
    groups.follow(
      connection.subscribe('groups:list', { snapshot: groups.tell, event: groups.tell, error: ended('groups:list', groups.tell) })
    )
    panels.follow(
      connection.subscribe('panels:list', { snapshot: panels.tell, event: panels.tell, error: ended('panels:list', panels.tell) })
    )
  })

  const ended =
    (channel: string, tell: (state: null) => void) =>
    (error: Error): void => {
      log(`host: ${channel} ended (${error.message})`)
      tell(null)
    }
  const listening =
    <T>(state: Kept<T>) =>
    (listener: (value: T | null) => void): (() => void) => {
      const stop = state.listen(listener)
      // Listening is reason enough to connect.
      void link.connection().catch(() => undefined)
      return stop
    }

  return {
    requests: {
      'panels:add': async (ask) => (await act()).request('panels:add', ask),
      'panels:keep': async (ask) => void (await (await act()).request('panels:keep', ask)),
      'panels:remove': async (ask) => void (await (await act()).request('panels:remove', ask)),
      'groups:add': async (ask) => (await act()).request('groups:add', ask),
      'groups:rename': async (ask) => void (await (await act()).request('groups:rename', ask)),
      'groups:remove': async (ask) => void (await (await act()).request('groups:remove', ask)),
      'groups:order': async (ask) => void (await (await act()).request('groups:order', ask))
    },
    events: { 'groups:list': listening(groups), 'panels:list': listening(panels) }
  }
}

interface Kept<T> {
  tell: (state: T | null) => void
  listen: (listener: (state: T | null) => void) => () => void
  /** Follows this connection's word in place of the last one's. */
  follow: (subscription: HostSubscription) => void
}

/** What a host last said, for a listener that comes after it. */
function kept<T>(): Kept<T> {
  const listeners = new Set<(state: T | null) => void>()
  let latest: T | null = null
  let subscription: HostSubscription | null = null
  return {
    tell: (state) => {
      latest = state
      for (const listener of listeners) listener(state)
    },
    listen: (listener) => {
      listeners.add(listener)
      listener(latest)
      return () => {
        listeners.delete(listener)
      }
    },
    follow: (next) => {
      subscription?.unsubscribe()
      subscription = next
    }
  }
}
