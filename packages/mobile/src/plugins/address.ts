import type { HostId } from '../runtime/types'

/** As the plugin SDK's manifest has them (`ID_PATTERN`, `NAME_PATTERN`). */
const PLUGIN_ID = /^[a-z0-9][a-z0-9-]{0,62}$/
const PAGE_NAME = /^[a-z0-9][a-z0-9-]{0,31}$/
const HOST_LABEL = /^[a-z0-9]{1,63}$/

export type Surface = 'panel' | 'tab'

export const isPluginId = (id: unknown): id is string => typeof id === 'string' && PLUGIN_ID.test(id)
/** As the app makes a host's id (`runtime/hosts.ts`), which is a label of its pages' origins too. */
export const isHostId = (id: unknown): id is HostId => typeof id === 'string' && HOST_LABEL.test(id)
export const isPageName = (name: unknown): name is string => typeof name === 'string' && PAGE_NAME.test(name)

/** One origin for each plugin on each host, under a name that never resolves (RFC 6761). */
export function androidOrigin(host: HostId, plugin: string): string {
  if (!isHostId(host) || !isPluginId(plugin)) throw new Error('No origin can be made of these names')
  return `https://${plugin}.${host}.floti-plugin.invalid`
}

/** The same on an iPhone, of the scheme the app answers there itself. */
export function iosOrigin(host: HostId, plugin: string): string {
  if (!isHostId(host) || !isPluginId(plugin)) throw new Error('No origin can be made of these names')
  return `floti-plugin://${plugin}.${host}`
}

/** `floti-plugin://tasks/panel/index.html?a=b` as `/panel/index.html?a=b`, or null for an address that is not `plugin`'s. */
export function pathOf(url: string, plugin: string): string | null {
  const match = /^floti-plugin:\/\/([^/?#]+)(\/[^#]*)?/.exec(url)
  return match && match[1] === plugin ? (match[2] ?? '/') : null
}

/** What names one page of one plugin on one host, in a link and on the home screen. */
export interface PageAddress {
  readonly hostId: HostId
  readonly plugin: string
  readonly surface: Surface
  readonly name: string
}

/** The page as a link into the app, as a shortcut on the home screen opens it. */
export function linkTo({ hostId, plugin, surface, name }: PageAddress): string {
  return `floti://plugin/${hostId}/${plugin}/${surface}/${name}`
}

/** What `linkTo` made of a page, or null. Any app may send a link, so it names a page and nothing more. */
export function readLink(link: string): PageAddress | null {
  const [, hostId, plugin, surface, name, rest] = /^floti:\/\/plugin\/([^/?#]+)\/([^/?#]+)\/([^/?#]+)\/([^/?#]+)(.*)$/.exec(link) ?? []
  if (!isHostId(hostId) || !isPluginId(plugin) || !isPageName(name) || rest !== '') return null
  return surface === 'panel' || surface === 'tab' ? { hostId, plugin, surface, name } : null
}
