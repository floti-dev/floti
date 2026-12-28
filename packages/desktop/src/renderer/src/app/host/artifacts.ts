import type { KeptArtifact } from '@floti/core/types'
import type { HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * The pages agents made that a host keeps (`crates/host/src/server/features/artifacts`): the list as it changes, and
 * one version's files and picture. A host of an earlier minor version does not serve the channels, and neither does one
 * that is not connected; both read null. Nothing is told until the host has answered once, if only that it cannot.
 */
export function createArtifactsAdapter(link: HostReach, log: (line: string) => void = () => undefined): HostAdapter {
  const listeners = new Set<(list: readonly KeptArtifact[] | null) => void>()
  let latest: readonly KeptArtifact[] | null | undefined
  let subscription: HostSubscription | null = null

  const tell = (list: readonly KeptArtifact[] | null): void => {
    latest = list
    for (const listener of listeners) listener(list)
  }

  link.onConnected((connection) => {
    subscription?.unsubscribe()
    const heard = ({ artifacts }: P.KeptArtifacts): void => tell(artifacts)
    subscription = connection.subscribe('artifacts:list', {
      snapshot: heard,
      event: heard,
      error: (error) => {
        log(`host: artifacts:list ended (${error.message})`)
        tell(null)
      }
    })
  })

  return {
    requests: {
      'artifacts:versions': async (ask) => (await (await link.connection()).request('artifacts:versions', ask)).versions,
      'artifacts:files': async (ask) => (await link.connection()).request('artifacts:files', ask),
      'artifacts:file': async (ask) => (await link.connection()).request('artifacts:file', ask),
      'artifacts:picture': async (ask) => (await (await link.connection()).request('artifacts:picture', ask)).picture,
      'artifacts:delete': async (ask) => {
        await (await forAction(link)()).request('artifacts:delete', ask)
      },
      'artifacts:restore': async (ask) => {
        await (await forAction(link)()).request('artifacts:restore', ask)
      },
      'artifacts:share': async (ask) => {
        await (await forAction(link)()).request('artifacts:share', ask)
      }
    },
    events: {
      'artifacts:list': (listener) => {
        listeners.add(listener)
        if (latest !== undefined) listener(latest)
        // Listening is reason enough to connect.
        void link.connection().catch(() => undefined)
        return () => {
          listeners.delete(listener)
        }
      }
    }
  }
}
