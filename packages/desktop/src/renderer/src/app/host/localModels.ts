import type * as P from '../../../../shared/host/protocol'
import type { HostSubscription } from '../../../../shared/host/client'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * A host's local models (`crates/host/src/local_models`): what it tells of them
 * on `localModels:status`, and what is asked of it. A host of an earlier minor
 * version does not serve the channel, and neither does one that is not
 * connected; both read null.
 */
export function createLocalModelsAdapter(link: HostReach, log: (line: string) => void = () => undefined): HostAdapter {
  const listeners = new Set<(state: P.LocalModelsState | null) => void>()
  let latest: P.LocalModelsState | null = null
  let subscription: HostSubscription | null = null

  const tell = (state: P.LocalModelsState | null): void => {
    latest = state
    for (const listener of listeners) listener(state)
  }

  /** The first look at the disk is made for the first subscriber, so a host is asked only once something listens. */
  const follow = (): void => {
    void link.connection().then(
      (connection) => {
        if (subscription !== null || listeners.size === 0) return
        subscription = connection.subscribe('localModels:status', {
          snapshot: tell,
          event: tell,
          error: (error) => {
            log(`host: localModels:status ended (${error.message})`)
            subscription = null
            tell(null)
          }
        })
      },
      () => undefined
    )
  }

  link.onConnected(() => {
    subscription?.unsubscribe()
    subscription = null
    if (listeners.size > 0) follow()
  })

  const connection = forAction(link)
  return {
    requests: {
      'localModels:look': async () => {
        await (await connection()).request('localModels:look', null)
      },
      'localModels:download': async () => {
        await (await connection()).request('localModels:download', null)
      },
      'localModels:stopDownload': async () => {
        await (await connection()).request('localModels:stopDownload', null)
      },
      'localModels:removeProgram': async () => {
        await (await connection()).request('localModels:removeProgram', null)
      },
      'localModels:unload': async (request) => {
        await (await connection()).request('localModels:unload', request)
      },
      'localModels:setOptions': async (request) => {
        await (await connection()).request('localModels:setOptions', request)
      }
    },
    events: {
      'localModels:status': (listener) => {
        listeners.add(listener)
        listener(latest)
        follow()
        return () => {
          listeners.delete(listener)
          if (listeners.size > 0) return
          subscription?.unsubscribe()
          subscription = null
          latest = null
        }
      }
    }
  }
}
