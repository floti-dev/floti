import { pluginPages } from '../../modules/plugin-page/src'
import { pluginOrigin } from '../plugins/origin'
import { Plugins } from '../plugins/plugins'
import type { HostsRuntime } from '../runtime/types'
import { clock } from '../session/clock'
import { pluginFiles, pluginLists } from './storage'

/** Follows the plugins of every host. Called once. */
export function startPlugins({ hosts }: HostsRuntime): Plugins {
  return new Plugins(hosts, {
    clock,
    lists: pluginLists,
    files: pluginFiles,
    forget: async (host, plugin) => {
      if (!(await pluginPages.forget(pluginOrigin(host, plugin)))) throw new Error('The browser did not delete it')
    },
    shortcuts: {
      pinned: () => pluginPages.pinned(),
      disable: (links) => pluginPages.disable(links, 'This plugin is gone.')
    },
    // Without the reason, which may name a path of the host's.
    log: (what) => console.warn(`Failed ${what}`)
  })
}
