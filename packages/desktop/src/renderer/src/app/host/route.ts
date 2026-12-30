import type { HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import type { RouteStatus } from '../../../../shared/ipc'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * How a host is reached from anywhere (`crates/host/src/route`), for
 * Settings > Computers & phones: whether it is on, joined to its relay, or why not. The
 * switch itself is the host's `reachAnywhere` setting.
 *
 * The host also says the address a phone reaches it by, which is a secret and
 * nothing this window needs: it goes no further than here. A host of an
 * earlier minor version does not serve the channel, and neither does one that
 * is not connected; both read null.
 */

function statusOf({ address, joined, problem }: P.RouteState): RouteStatus {
  return { on: address !== null || problem !== null, joined, problem }
}

export function createRouteAdapter(link: HostReach, log: (line: string) => void = () => undefined): HostAdapter {
  const listeners = new Set<(status: RouteStatus | null) => void>()
  let latest: RouteStatus | null = null
  let subscription: HostSubscription | null = null

  const tell = (status: RouteStatus | null): void => {
    latest = status
    for (const listener of listeners) listener(status)
  }

  link.onConnected((connection) => {
    subscription?.unsubscribe()
    const heard = (state: P.RouteState): void => tell(statusOf(state))
    subscription = connection.subscribe('route:state', {
      snapshot: heard,
      event: heard,
      error: (error) => {
        log(`host: route:state ended (${error.message})`)
        tell(null)
      }
    })
  })

  return {
    requests: {
      'route:newAddress': async () => {
        await (await forAction(link)()).request('route:newAddress', null)
      }
    },
    events: {
      'route:state': (listener) => {
        listeners.add(listener)
        listener(latest)
        // Listening is reason enough to connect.
        void link.connection().catch(() => undefined)
        return () => {
          listeners.delete(listener)
        }
      }
    }
  }
}
