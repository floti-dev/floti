import type { ServerShare, SharesStatus } from '@floti/core/types'
import type { HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * What a host shares of its sessions' servers and its artifacts on the user's
 * tailnet or by a public link (`crates/host/src/server/features/shares`), and
 * the asks to share a port or to stop; an artifact's are in `artifacts.ts`.
 * The switch itself is the host's `sharePages` setting. A host of an earlier
 * minor version does not serve the channel, and neither does one that is not
 * connected; both read null.
 */

function statusOf({ on, problem, shares, artifacts = [] }: P.SharesState): SharesStatus {
  const servers = shares.flatMap(({ source, phase, address, public: link }): ServerShare[] =>
    // A newer host may share more than ports.
    source.kind === 'sessionPort'
      ? [{ session: source.session, port: source.port, phase, address, ...(link === undefined ? {} : { public: link }) }]
      : []
  )
  return { on, problem, servers, artifacts }
}

export function createSharesAdapter(link: HostReach, log: (line: string) => void = () => undefined): HostAdapter {
  const listeners = new Set<(status: SharesStatus | null) => void>()
  let latest: SharesStatus | null = null
  let subscription: HostSubscription | null = null

  const tell = (status: SharesStatus | null): void => {
    latest = status
    for (const listener of listeners) listener(status)
  }

  link.onConnected((connection) => {
    subscription?.unsubscribe()
    const heard = (state: P.SharesState): void => tell(statusOf(state))
    subscription = connection.subscribe('shares:state', {
      snapshot: heard,
      event: heard,
      error: (error) => {
        log(`host: shares:state ended (${error.message})`)
        tell(null)
      }
    })
  })

  return {
    requests: {
      'shares:ask': async (ask) => {
        await (await forAction(link)()).request('shares:ask', ask)
      }
    },
    events: {
      'shares:state': (listener) => {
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
