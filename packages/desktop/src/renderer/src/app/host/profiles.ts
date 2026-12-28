import type { Profile } from '@floti/core/types'
import type { HostConnection, HostSubscription } from '../../../../shared/host/client'
import type * as P from '../../../../shared/host/protocol'
import { profileDraftToHost, profileFromHost, profileToHost } from '../../../../shared/host/records'
import type { DesktopBridge } from '../../../../shared/ipc'
import { forAction, type HostReach } from './history'
import type { HostAdapter } from './router'

/**
 * Saved profiles: they live in the host,
 * and the window lists, saves, pins, exports and imports them over its own
 * connection, in ipc.ts's shapes.
 *
 * On every connect it subscribes to the host's `profiles:changed` and hands
 * each list to the window, so whichever client wrote, every place that lists
 * profiles shows the change.
 *
 * The file dialogs stay the desktop's, on the user's own machine (`profileDialog:*`):
 * it saves the document `profile:export` answers where its save dialog says,
 * and hands `profile:import` the file its open dialog chose and read. The
 * question before `profile:delete` is the window's own (`DeleteProfileDialog`),
 * asked before the request is made.
 *
 * A list asked for before the window reached the host waits for it, and with
 * no host it rejects with the sentence saying why, never an empty list
 * standing in for "could not look".
 */

export interface ProfilesAdapterDeps {
  link: HostReach
  /** The preload's bridge, for the desktop's own dialogs. */
  own: Pick<DesktopBridge, 'invoke'>
  log?: (line: string) => void
}

export function createProfilesAdapter({ link, own, log = () => undefined }: ProfilesAdapterDeps): HostAdapter {
  const listeners = new Set<(profiles: Profile[]) => void>()
  let subscription: HostSubscription | null = null

  const host = (): Promise<HostConnection> => link.connection()
  /** For what a person starts: fails at once, with a short sentence, while this PC's host cannot be used. */
  const act = forAction(link)
  const take = (listed: readonly P.Profile[]): void => {
    const profiles = listed.map(profileFromHost)
    for (const listener of listeners) listener(profiles)
  }

  link.onConnected((connection) => {
    subscription?.unsubscribe()
    subscription = connection.subscribe('profiles:changed', {
      snapshot: take,
      event: take,
      error: (error) => log(`host: profiles:changed ended (${error.message})`)
    })
  })

  return {
    requests: {
      'profile:list': async () => (await (await host()).request('profile:list', null)).map(profileFromHost),

      'profile:save': async (request) => {
        const saved = await (await act()).request('profile:save', { id: request.id ?? null, draft: profileDraftToHost(request.draft) })
        return { profile: saved.profile === null ? null : profileFromHost(saved.profile), problems: saved.problems }
      },

      // An id the host does not list is refused here, with nothing sent.
      'profile:delete': async ({ id }) => {
        const connection = await act()
        const known = (await connection.request('profile:list', null)).some((p) => p.id === id)
        if (!known) return { deleted: false }
        return { deleted: (await connection.request('profile:delete', { id })).deleted }
      },

      'profile:restore': async (profile) => {
        const back = await (await act()).request('profile:restore', profileToHost(profile))
        return { profile: back.profile === null ? null : profileFromHost(back.profile), problems: back.problems }
      },

      'profile:pin': async ({ ids }) => (await (await act()).request('profile:pin', { ids })).map(profileFromHost),

      'profile:export': async ({ id }) => {
        const document = await (await act()).request('profile:export', { id })
        return own.invoke('profileDialog:export', { fileName: document.fileName, yaml: document.yaml })
      },

      'profile:import': async () => {
        const chosen = await own.invoke('profileDialog:import')
        if (chosen.cancelled) return { profile: null, cancelled: true }
        if ('error' in chosen) return { profile: null, cancelled: false, error: chosen.error }
        const imported = await (await act()).request('profile:import', { fileName: chosen.fileName, yaml: chosen.yaml })
        return {
          profile: imported.profile === null ? null : profileFromHost(imported.profile),
          cancelled: false,
          ...(imported.error === null ? {} : { error: imported.error }),
          ...(imported.renamedTo === null ? {} : { renamedTo: imported.renamedTo })
        }
      }
    },
    events: {
      'profiles:changed': (listener) => {
        listeners.add(listener)
        void host().catch(() => undefined)
        return () => {
          listeners.delete(listener)
        }
      }
    }
  }
}
