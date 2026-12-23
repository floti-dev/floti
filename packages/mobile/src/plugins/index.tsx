import { createContext, type ReactNode, use } from 'react'
import { useStore } from '../hosts'
import type { HostId } from '../runtime/types'
import type { HostPlugins, PluginList, Plugins } from './plugins'

const PluginsContext = createContext<Plugins | null>(null)

/** Gives what is in it the plugins of the app's hosts. */
export function PluginsProvider({ plugins, children }: { plugins: Plugins; children: ReactNode }) {
  return <PluginsContext value={plugins}>{children}</PluginsContext>
}

function usePlugins(): Plugins {
  const plugins = use(PluginsContext)
  if (!plugins) throw new Error('usePlugins is called outside PluginsProvider')
  return plugins
}

/** Every host's plugins, in the order of the hosts. */
export function useAllPlugins(): readonly HostPlugins[] {
  return useStore(usePlugins().hosts)
}

/** What each of them has, drawn again when any of it changes. */
export function usePluginLists(): readonly PluginList[] {
  return useStore(usePlugins().lists)
}

/** One host's plugins, or null for one the user has removed. */
export function useHostPlugins(id: HostId): HostPlugins | null {
  const plugins = usePlugins()
  useStore(plugins.hosts)
  return plugins.get(id)
}
