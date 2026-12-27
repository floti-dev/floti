import { PLUGIN_PAGES_MAX, pluginPageId, type PluginPage } from '../plugins/tabs'
import { paneId, type PaneRef } from './panes'

/**
 * The pages of a plugin that declares `pageStrip`, as data.
 *
 * Such a plugin has one panel (`plugin-pages`), and every `floti.tabs.open` is
 * a page inside it rather than a panel of its own. The pages live in the
 * panel's ref, so they move and are written down with it, and every rule
 * about them is here rather than discovered in a window.
 *
 * A page is named by `pluginPageId`, which is also its frame's key.
 */

export type PluginPagesRef = Extract<PaneRef, { kind: 'plugin-pages' }>

/** The page in front: `active`, or the last page when that one is gone. */
export function frontPluginPage(ref: PluginPagesRef): PluginPage | null {
  if (ref.active !== null) {
    const found = ref.pages.find((page) => pluginPageId(ref.plugin, page) === ref.active)
    if (found !== undefined) return found
  }
  return ref.pages.at(-1) ?? null
}

/** Whether one of the pages has this id. */
const holds = ({ plugin, pages }: PluginPagesRef, id: string | null): boolean =>
  id !== null && pages.some((page) => pluginPageId(plugin, page) === id)

/** The pages with one more at the end, and the oldest not in front making room for it when the strip is full. */
function appended(ref: PluginPagesRef, page: PluginPage): PluginPage[] {
  const pages = [...ref.pages, page]
  if (pages.length <= PLUGIN_PAGES_MAX) return pages
  const front = ref.active
  const oldest = pages.findIndex((candidate) => pluginPageId(ref.plugin, candidate) !== front)
  return pages.filter((_, index) => index !== oldest)
}

/** The page standing as the strip's preview, or null. */
export const pluginPreview = (strip: PluginPagesRef): string | null =>
  strip.preview !== undefined && holds(strip, strip.preview) ? strip.preview : null

/**
 * The strip with `page` in front.
 *
 * With `keep` false it stands as the strip's preview, and the next one opened
 * that way takes its place rather than adding a page. A page opened to keep
 * goes at the end, and opening the preview itself to keep ends its being one.
 */
export function placePluginPage(strip: PluginPagesRef, page: PluginPage, keep: boolean): PluginPagesRef {
  const { plugin } = strip
  const id = pluginPageId(plugin, page)
  const still = pluginPreview(strip)
  if (holds(strip, id)) {
    const pages = strip.pages.map((each) =>
      page.title !== null && pluginPageId(plugin, each) === id ? { ...each, title: page.title } : each
    )
    return { ...strip, pages, active: id, preview: keep && still === id ? null : still }
  }
  if (!keep && still !== null) {
    const pages = strip.pages.map((each) => (pluginPageId(plugin, each) === still ? page : each))
    return { ...strip, pages, active: id, preview: id }
  }
  return { ...strip, pages: appended(strip, page), active: id, preview: keep ? still : id }
}

/** The strip with this page kept: the next one opened takes a place of its own. */
export const keepPluginPage = (strip: PluginPagesRef, id: string): PluginPagesRef =>
  pluginPreview(strip) === id ? { ...strip, preview: null } : strip

/** The strip with this page in front, or as it was when it has no such page. */
export const showPluginPage = (strip: PluginPagesRef, id: string): PluginPagesRef =>
  strip.active !== id && holds(strip, id) ? { ...strip, active: id } : strip

/**
 * The strip without a page, or null without the last of them, which closes the
 * panel. The one in front hands the front to the page that slides into its
 * place: the next one, or the one before when it was last.
 */
export function closePluginPage(strip: PluginPagesRef, id: string): PluginPagesRef | null {
  const { plugin } = strip
  const index = strip.pages.findIndex((page) => pluginPageId(plugin, page) === id)
  if (index < 0) return strip
  const pages = strip.pages.filter((_, at) => at !== index)
  const neighbour = pages[index] ?? pages[index - 1]
  if (neighbour === undefined) return null
  const wasFront = frontPluginPage(strip) === strip.pages[index]
  return { ...strip, pages, active: wasFront ? pluginPageId(plugin, neighbour) : strip.active }
}

/**
 * A plugin's panel with a title its page set (`floti.surface.setTitle`), or
 * the manifest's back (null). `key` is the page's frame's key: the panel's
 * `paneId`, or a page's id in a strip.
 */
export function retitlePluginSurface<T extends PaneRef>(ref: T, key: string, title: string | null): T {
  if (ref.kind === 'plugin') return paneId(ref) === key && ref.title !== title ? { ...ref, title } : ref
  if (ref.kind !== 'plugin-pages') return ref
  const isIts = (page: PluginPage): boolean => pluginPageId(ref.plugin, page) === key && page.title !== title
  return ref.pages.some(isIts) ? { ...ref, pages: ref.pages.map((page) => (isIts(page) ? { ...page, title } : page)) } : ref
}
