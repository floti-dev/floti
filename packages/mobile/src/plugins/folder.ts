import { isHostId, isPluginId } from './address'
import type { HostId } from '../runtime/types'

/**
 * The folders under the one for plugins, for what is kept of `plugin`, or of
 * all of `host`'s. A plugin's id is its host's word, and a folder is deleted
 * whole, so nothing else is let near a path.
 */
export function folderNames(host: HostId, plugin?: string): string[] {
  if (!isHostId(host)) throw new Error('This is not the id of a host')
  if (plugin === undefined) return [host]
  if (!isPluginId(plugin)) throw new Error('This is not the id of a plugin')
  return [host, plugin]
}

/** Whether the folder `uri` is under `parent`, and not `parent` itself, as both are once resolved. */
export function isUnder(uri: string, parent: string): boolean {
  const [inner, outer] = [uri, parent].map((each) => each.replace(/\/+$/, ''))
  if (inner === undefined || outer === undefined || !inner.startsWith(`${outer}/`)) return false
  return inner
    .slice(outer.length + 1)
    .split('/')
    .every((name) => !['', '.', '..'].includes(name.replace(/%2e/gi, '.')))
}
